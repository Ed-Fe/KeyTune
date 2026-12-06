#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include "quickjs.h"

#define MAX_SOURCE_BYTES (256 * 1024)
#define MAX_JSON_BYTES (32 * 1024)
#define TIME_BUDGET_NS INT64_C(2000000000)

static int64_t monotonic_ns(void)
{
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0)
        return 0;
    return (int64_t)now.tv_sec * INT64_C(1000000000) + now.tv_nsec;
}

static int interrupted(JSContext *ctx, void *opaque)
{
    (void)ctx;
    int64_t now = monotonic_ns();
    return now == 0 || now >= *(const int64_t *)opaque;
}

/* Copy plain bytes with explicit bounds and a terminator required by QuickJS parsers. */
static char *copy_buffer(JNIEnv *env, jbyteArray bytes, jsize limit, size_t *length)
{
    if (!bytes)
        return NULL;
    jsize size = (*env)->GetArrayLength(env, bytes);
    if (size < 1 || size > limit)
        return NULL;
    char *buffer = malloc((size_t)size + 1);
    if (!buffer)
        return NULL;
    (*env)->GetByteArrayRegion(env, bytes, 0, size, (jbyte *)buffer);
    if ((*env)->ExceptionCheck(env)) {
        free(buffer);
        return NULL;
    }
    buffer[size] = '\0';
    *length = (size_t)size;
    return buffer;
}

/* A fresh QuickJS context per call, no libc, host callbacks, module loader or pending-job pump. */
static JSValue evaluate_view(JSContext *ctx, const char *source, size_t source_size,
                             const char *input, size_t input_size)
{
    JSValue module = JS_Eval(ctx, source, source_size, "plugin.mjs",
                             JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY);
    if (JS_IsException(module))
        return JS_EXCEPTION;

    /* Keep the module alive while retrieving its exports. EvalFunction consumes its argument. */
    JSValue execution = JS_EvalFunction(ctx, JS_DupValue(ctx, module));
    JSValue result = JS_EXCEPTION;
    if (!JS_IsException(execution) && JS_PromiseState(ctx, execution) == JS_PROMISE_FULFILLED) {
        JSValue exports = JS_GetModuleNamespace(ctx, JS_VALUE_GET_PTR(module));
        if (!JS_IsException(exports)) {
            JSValue render = JS_GetPropertyStr(ctx, exports, "render");
            if (JS_IsFunction(ctx, render)) {
                JSValue state = JS_ParseJSON(ctx, input, input_size, "view-input.json");
                if (!JS_IsException(state)) {
                    JSValue view = JS_Call(ctx, render, JS_UNDEFINED, 1, &state);
                    if (JS_IsObject(view) && JS_PromiseState(ctx, view) == JS_PROMISE_NOT_A_PROMISE)
                        result = JS_JSONStringify(ctx, view, JS_UNDEFINED, JS_UNDEFINED);
                    JS_FreeValue(ctx, view);
                }
                JS_FreeValue(ctx, state);
            }
            JS_FreeValue(ctx, render);
        }
        JS_FreeValue(ctx, exports);
    }
    JS_FreeValue(ctx, execution);
    JS_FreeValue(ctx, module);
    return result;
}

JNIEXPORT jbyteArray JNICALL
Java_io_github_edfe_keytune_plugins_exec_PortablePluginViewNative_evaluateView(
    JNIEnv *env, jclass type, jbyteArray source_bytes, jbyteArray input_bytes)
{
    (void)type;
    int64_t deadline = monotonic_ns();
    if (!deadline)
        return NULL;
    deadline += TIME_BUDGET_NS;

    size_t source_size = 0, input_size = 0;
    char *source = copy_buffer(env, source_bytes, MAX_SOURCE_BYTES, &source_size);
    if (!source)
        return NULL;
    char *input = copy_buffer(env, input_bytes, MAX_JSON_BYTES, &input_size);
    if (!input) {
        free(source);
        return NULL;
    }

    jbyteArray reply = NULL;
    JSRuntime *rt = JS_NewRuntime();
    if (rt) {
        JS_SetMemoryLimit(rt, 16 * 1024 * 1024);
        JS_SetMaxStackSize(rt, 512 * 1024);
        JS_SetInterruptHandler(rt, interrupted, &deadline);
        JSContext *ctx = JS_NewContext(rt);
        if (ctx) {
            JSValue value = evaluate_view(ctx, source, source_size, input, input_size);
            if (JS_IsString(value) && !interrupted(ctx, &deadline)) {
                size_t length = 0;
                const char *json = JS_ToCStringLen(ctx, &length, value);
                if (json && length > 0 && length <= MAX_JSON_BYTES && json[0] == '{') {
                    reply = (*env)->NewByteArray(env, (jsize)length);
                    if (reply)
                        (*env)->SetByteArrayRegion(env, reply, 0, (jsize)length, (const jbyte *)json);
                }
                if (json)
                    JS_FreeCString(ctx, json);
            }
            JS_FreeValue(ctx, value);
            JS_FreeContext(ctx);
        }
        JS_FreeRuntime(rt);
    }
    free(input);
    free(source);
    return reply;
}
