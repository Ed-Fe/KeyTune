#include <jni.h>
#include <stdint.h>
#include <time.h>
#include "quickjs.h"

#define MAX_JSON_BYTES 4096
#define TIME_BUDGET_NS INT64_C(2000000000)

/* Checked-in, self-contained script. No caller, package, URI or filesystem
 * supplies source. The output is computed in the engine by this script.
 * No QuickJS libc, I/O, module import or host callbacks are installed. */
static const char fixture[] =
    "(() => { 'use strict';\n"
    "  const media = ['Rádio de exemplo', 'Faixa de exemplo'];\n"
    "  return JSON.stringify({ version: 1, id: 'portable-demo',\n"
    "    title: 'Demonstração de plugin', controls: [\n"
    "      { id: 'heading', kind: 'heading', label: 'Arquivo de demonstração' },\n"
    "      { id: 'summary', kind: 'label', label: media.length + ' itens de exemplo' },\n"
    "      { id: 'search', kind: 'text', label: 'Pesquisar mídia' },\n"
    "      { id: 'audio', kind: 'checkbox', label: 'Somente áudio' },\n"
    "      { id: 'preview', kind: 'button', label: 'Prévia' }\n"
    "    ]\n"
    "  });\n"
    "})()";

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

JNIEXPORT jbyteArray JNICALL
Java_io_github_edfe_keytune_plugins_exec_PortablePluginDemoNative_evaluateFixture(
    JNIEnv *env, jclass type)
{
    (void)type;
    int64_t deadline = monotonic_ns();
    if (!deadline)
        return NULL;
    deadline += TIME_BUDGET_NS;
    JSRuntime *rt = JS_NewRuntime();
    if (!rt)
        return NULL;
    JS_SetMemoryLimit(rt, 16 * 1024 * 1024);
    JS_SetMaxStackSize(rt, 512 * 1024);
    JS_SetInterruptHandler(rt, interrupted, &deadline);
    JSContext *ctx = JS_NewContext(rt);
    jbyteArray reply = NULL;
    if (ctx) {
        JSValue value = JS_Eval(ctx, fixture, sizeof(fixture) - 1, "built-in-demo.js",
                                JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_STRICT);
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
    return reply;
}
