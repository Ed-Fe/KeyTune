/* The Windows production worker compiles only the bounded portable view path.
 * The source/host-capability broker below is compiled only in the proof target. */
#include "quickjs.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#endif

enum {
    MAX_SOURCE = 256 * 1024,
    MAX_JSON = 512 * 1024,
    MAX_VIEW_JSON = 32 * 1024,
    MAX_CALLS = 32,
    MAX_JOBS = 256,
    MAX_RUNTIME_MS = 2000
};

typedef struct {
    uint64_t deadline;
    unsigned calls;
    unsigned jobs;
    int failed;
} Run;

static uint64_t monotonic_ms(void)
{
#ifdef _WIN32
    return GetTickCount64();
#else
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return UINT64_MAX;
    return (uint64_t)ts.tv_sec * 1000 + (uint64_t)ts.tv_nsec / 1000000;
#endif
}

static int interrupt(JSContext *ctx, void *opaque)
{
    (void)ctx;
    return monotonic_ms() >= ((Run *)opaque)->deadline;
}

/* The only imported module is the entry provided as bytes by the trusted host. */
static JSModuleDef *deny_import(JSContext *ctx, const char *name, void *opaque)
{
    (void)name;
    (void)opaque;
    JS_ThrowReferenceError(ctx, "Module imports are disabled in this runner");
    return NULL;
}

/* A complete JSON line, not an arbitrarily long pipe allocation. */
static char *read_line(size_t cap, size_t *length)
{
    char *line = malloc(cap + 1);
    int ch;
    if (!line)
        return NULL;
    for (*length = 0; *length <= cap; ++*length) {
        ch = fgetc(stdin);
        if (ch == '\n') {
            line[*length] = 0;
            return line;
        }
        if (ch == EOF || ch == 0 || *length == cap)
            break;
        line[*length] = (char)ch;
    }
    free(line);
    return NULL;
}

static char *read_source(size_t *length)
{
    size_t digits, i, n = 0;
    char *header = read_line(8, &digits);
    if (!header)
        return NULL;
    for (i = 0; i < digits; ++i) {
        unsigned char ch = (unsigned char)header[i];
        if (ch < '0' || ch > '9') {
            free(header);
            return NULL;
        }
        n = n * 10 + (ch - '0');
    }
    free(header);
    if (!n || n > MAX_SOURCE)
        return NULL;
    char *source = malloc(n + 1);
    if (!source)
        return NULL;
    if (fread(source, 1, n, stdin) != n || fgetc(stdin) != '\n') {
        free(source);
        return NULL;
    }
    source[n] = 0;
    *length = n;
    return source;
}

#ifndef KEYTUNE_VIEW_ONLY
static const char *const capabilities[] = {"http.request", "html.select"};

static JSValue own_member(JSContext *ctx, JSValueConst this_value, const char *name);

static JSValue host_call(JSContext *ctx, JSValueConst this_value, int argc,
                         JSValueConst *argv, int magic)
{
    (void)this_value;
    Run *run = JS_GetContextOpaque(ctx);
    if (run->failed || run->calls >= MAX_CALLS || interrupt(ctx, run))
        return JS_ThrowInternalError(ctx, "Host call budget exceeded");
    if (argc != 1 || !JS_IsObject(argv[0]) || JS_IsArray(argv[0]))
        return JS_ThrowTypeError(ctx, "Expected a single object");

    unsigned call_id = ++run->calls;
    JSValue json = JS_JSONStringify(ctx, argv[0], JS_UNDEFINED, JS_UNDEFINED);
    if (!JS_IsString(json)) {
        if (JS_IsException(json))
            return json;
        JS_FreeValue(ctx, json);
        return JS_ThrowTypeError(ctx, "Expected serializable arguments");
    }
    size_t length = 0;
    const char *encoded = JS_ToCStringLen(ctx, &length, json);
    JS_FreeValue(ctx, json);
    if (!encoded)
        return JS_EXCEPTION;
    if (length > MAX_JSON || encoded[0] != '{') {
        JS_FreeCString(ctx, encoded);
        return JS_ThrowRangeError(ctx, "Host request too large");
    }
    int io = fprintf(stdout, "{\"type\":\"call\",\"id\":%u,\"method\":\"%s\",\"args\":",
                     call_id, capabilities[magic]);
    if (io < 0 || fwrite(encoded, 1, length, stdout) != length ||
        fputs("}\n", stdout) == EOF || fflush(stdout) == EOF) {
        JS_FreeCString(ctx, encoded);
        run->failed = 1;
        return JS_ThrowInternalError(ctx, "Host transport failed");
    }
    JS_FreeCString(ctx, encoded);

    char *reply = read_line(MAX_JSON, &length);
    if (!reply || interrupt(ctx, run)) {
        free(reply);
        run->failed = 1;
        return JS_ThrowInternalError(ctx, "Host transport failed");
    }
    JSValue envelope = JS_ParseJSON(ctx, reply, length, "<host-response>");
    free(reply);
    if (JS_IsException(envelope) || !JS_IsObject(envelope) || JS_IsArray(envelope)) {
        JS_FreeValue(ctx, envelope);
        run->failed = 1;
        return JS_ThrowInternalError(ctx, "Invalid host response");
    }
    JSValue id = own_member(ctx, envelope, "id");
    JSValue ok = own_member(ctx, envelope, "ok");
    double id_number = 0;
    int valid = JS_IsNumber(id) && !JS_ToFloat64(ctx, &id_number, id) &&
                id_number == call_id && JS_IsBool(ok);
    int allowed = valid && JS_ToBool(ctx, ok) == 1;
    JS_FreeValue(ctx, id);
    JS_FreeValue(ctx, ok);
    JSValue value = allowed ? own_member(ctx, envelope, "value") : JS_UNDEFINED;
    JS_FreeValue(ctx, envelope);
    if (!valid || (allowed && (JS_IsUndefined(value) || JS_IsException(value)))) {
        run->failed = 1;
        return JS_ThrowInternalError(ctx, "Invalid host response");
    }
    if (!allowed)
        return JS_ThrowInternalError(ctx, "Host denied operation");
    return value;
}

static int add_capability(JSContext *ctx, JSValueConst api, const char *module,
                          const char *method, int magic)
{
    JSValue group = JS_NewObjectProto(ctx, JS_NULL);
    if (JS_IsException(group))
        return -1;
    JSValue function = JS_NewCFunctionMagic(ctx, host_call, method, 1,
                                           JS_CFUNC_generic_magic, magic);
    if (JS_IsException(function) || JS_DefinePropertyValueStr(ctx, group, method,
                                                             function, JS_PROP_ENUMERABLE) < 0) {
        JS_FreeValue(ctx, group);
        return -1;
    }
    return JS_DefinePropertyValueStr(ctx, api, module, group, JS_PROP_ENUMERABLE);
}

static JSValue build_api(JSContext *ctx)
{
    JSValue api = JS_NewObjectProto(ctx, JS_NULL);
    if (JS_IsException(api))
        return api;
    if (add_capability(ctx, api, "http", "request", 0) < 0 ||
        add_capability(ctx, api, "html", "select", 1) < 0) {
        JS_FreeValue(ctx, api);
        return JS_EXCEPTION;
    }
    return api;
}

#endif /* !KEYTUNE_VIEW_ONLY */

static JSValue own_member(JSContext *ctx, JSValueConst this_value, const char *name)
{
    if (!JS_IsObject(this_value))
        return JS_ThrowTypeError(ctx, "Invalid plugin export");
    JSAtom atom = JS_NewAtom(ctx, name);
    if (atom == JS_ATOM_NULL)
        return JS_EXCEPTION;
    JSPropertyDescriptor desc;
    int ret = JS_GetOwnProperty(ctx, &desc, this_value, atom);
    JS_FreeAtom(ctx, atom);
    if (ret < 0)
        return JS_EXCEPTION;
    if (ret == 0)
        return JS_ThrowTypeError(ctx, "Missing plugin export");
    const int accessor = (desc.flags & JS_PROP_TMASK) == JS_PROP_GETSET;
    JS_FreeValue(ctx, desc.getter);
    JS_FreeValue(ctx, desc.setter);
    if (accessor) {
        JS_FreeValue(ctx, desc.value);
        return JS_ThrowTypeError(ctx, "Plugin exports must be data properties");
    }
    return desc.value;
}

/* Consumes value. No event loop, timers, workers, or asynchronous host I/O. */
#ifndef KEYTUNE_VIEW_ONLY
static JSValue settle(JSRuntime *runtime, JSContext *ctx, Run *run, JSValue value)
{
    if (!JS_IsPromise(value))
        return value;
    while (JS_PromiseState(ctx, value) == JS_PROMISE_PENDING) {
        JSContext *job_context;
        if (run->failed || run->jobs >= MAX_JOBS || interrupt(ctx, run) ||
            !JS_IsJobPending(runtime))
            break;
        ++run->jobs;
        if (JS_ExecutePendingJob(runtime, &job_context) <= 0)
            break;
    }
    JSValue result = JS_PromiseState(ctx, value) == JS_PROMISE_FULFILLED
                         ? JS_PromiseResult(ctx, value)
                         : JS_ThrowInternalError(ctx, "Plugin promise did not fulfill");
    JS_FreeValue(ctx, value);
    return result;
}

static int valid_name(const char *value, size_t length)
{
    if (!length || length > 64)
        return 0;
    for (size_t i = 0; i < length; ++i) {
        char ch = value[i];
        if (!((ch >= 'a' && ch <= 'z') || (ch >= '0' && ch <= '9') ||
              ((ch == '-' || ch == '_') && i > 0)))
            return 0;
    }
    return 1;
}

static int run_plugin(JSRuntime *runtime, JSContext *ctx, Run *run,
                      const char *source, size_t source_length, JSValueConst invocation)
{
    int code = 1;
    JSValue source_id = JS_UNDEFINED, op = JS_UNDEFINED, args = JS_UNDEFINED;
    JSValue compiled = JS_UNDEFINED, module_value = JS_UNDEFINED, evaluated = JS_UNDEFINED;
    JSValue name_space = JS_UNDEFINED, factory = JS_UNDEFINED, api = JS_UNDEFINED;
    JSValue plugin = JS_UNDEFINED, sources = JS_UNDEFINED, instance = JS_UNDEFINED;
    JSValue operation = JS_UNDEFINED, result = JS_UNDEFINED, json = JS_UNDEFINED;
    const char *id_text = NULL, *op_text = NULL, *encoded = NULL;
    size_t id_length = 0, op_length = 0, length = 0;

    source_id = own_member(ctx, invocation, "source");
    op = own_member(ctx, invocation, "operation");
    args = own_member(ctx, invocation, "args");
    if (!JS_IsString(source_id) || !JS_IsString(op) ||
        !JS_IsObject(args) || JS_IsArray(args))
        goto done;
    id_text = JS_ToCStringLen(ctx, &id_length, source_id);
    op_text = JS_ToCStringLen(ctx, &op_length, op);
    if (!id_text || !op_text || !valid_name(id_text, id_length) ||
        !valid_name(op_text, op_length) ||
        (strcmp(op_text, "search") && strcmp(op_text, "browse") &&
         strcmp(op_text, "details")))
        goto done;

    compiled = JS_Eval(ctx, source, source_length, "plugin.mjs",
                       JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY);
    if (JS_IsException(compiled))
        goto done;
    JSModuleDef *module = JS_VALUE_GET_PTR(compiled);
    module_value = JS_DupValue(ctx, compiled);
    evaluated = settle(runtime, ctx, run, JS_EvalFunction(ctx, compiled));
    compiled = JS_UNDEFINED;
    if (JS_IsException(evaluated))
        goto done;

    name_space = JS_GetModuleNamespace(ctx, module);
    factory = own_member(ctx, name_space, "createPlugin");
    api = build_api(ctx);
    if (!JS_IsFunction(ctx, factory) || JS_IsException(api))
        goto done;
    plugin = settle(runtime, ctx, run, JS_Call(ctx, factory, JS_UNDEFINED, 1,
                                               (JSValueConst *)&api));
    sources = own_member(ctx, plugin, "sources");
    instance = own_member(ctx, sources, id_text);
    operation = own_member(ctx, instance, op_text);
    if (!JS_IsFunction(ctx, operation))
        goto done;
    result = settle(runtime, ctx, run, JS_Call(ctx, operation, instance, 1,
                                               (JSValueConst *)&args));
    if (!JS_IsObject(result) || JS_IsArray(result))
        goto done;
    json = JS_JSONStringify(ctx, result, JS_UNDEFINED, JS_UNDEFINED);
    if (!JS_IsString(json))
        goto done;
    encoded = JS_ToCStringLen(ctx, &length, json);
    if (!encoded || encoded[0] != '{' || length > MAX_JSON || run->failed || interrupt(ctx, run))
        goto done;
    if (fputs("{\"type\":\"result\",\"value\":", stdout) != EOF &&
        fwrite(encoded, 1, length, stdout) == length &&
        fputs("}\n", stdout) != EOF && fflush(stdout) != EOF)
        code = 0;

done:
    if (encoded) JS_FreeCString(ctx, encoded);
    if (op_text) JS_FreeCString(ctx, op_text);
    if (id_text) JS_FreeCString(ctx, id_text);
    JS_FreeValue(ctx, json);
    JS_FreeValue(ctx, result);
    JS_FreeValue(ctx, operation);
    JS_FreeValue(ctx, instance);
    JS_FreeValue(ctx, sources);
    JS_FreeValue(ctx, plugin);
    JS_FreeValue(ctx, api);
    JS_FreeValue(ctx, factory);
    JS_FreeValue(ctx, name_space);
    JS_FreeValue(ctx, evaluated);
    JS_FreeValue(ctx, module_value);
    JS_FreeValue(ctx, compiled);
    JS_FreeValue(ctx, args);
    JS_FreeValue(ctx, op);
    JS_FreeValue(ctx, source_id);
    return code;
}

#endif /* !KEYTUNE_VIEW_ONLY */

/* This entry is intentionally separate from the fixture source broker:
 * no build_api(), host calls, pending job pump, or capabilities at all. */
static int render_view(JSContext *ctx, Run *run, const char *source,
                       size_t source_length, JSValueConst invocation)
{
    int code = 1;
    size_t length = 0;
    const char *encoded = NULL;
    JSValue input = own_member(ctx, invocation, "input");
    JSValue module = JS_UNDEFINED, executed = JS_UNDEFINED;
    JSValue exports = JS_UNDEFINED, render = JS_UNDEFINED;
    JSValue view = JS_UNDEFINED, json = JS_UNDEFINED;
    if (!JS_IsObject(input) || JS_IsArray(input))
        goto done;
    module = JS_Eval(ctx, source, source_length, "plugin.mjs",
                     JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY);
    if (JS_IsException(module))
        goto done;
    executed = JS_EvalFunction(ctx, JS_DupValue(ctx, module));
    if (JS_PromiseState(ctx, executed) != JS_PROMISE_FULFILLED)
        goto done;
    exports = JS_GetModuleNamespace(ctx, JS_VALUE_GET_PTR(module));
    if (JS_IsException(exports))
        goto done;
    render = own_member(ctx, exports, "render");
    if (!JS_IsFunction(ctx, render))
        goto done;
    view = JS_Call(ctx, render, JS_UNDEFINED, 1, (JSValueConst *)&input);
    if (!JS_IsObject(view) || JS_IsArray(view) ||
        JS_PromiseState(ctx, view) != JS_PROMISE_NOT_A_PROMISE)
        goto done;
    json = JS_JSONStringify(ctx, view, JS_UNDEFINED, JS_UNDEFINED);
    if (!JS_IsString(json))
        goto done;
    encoded = JS_ToCStringLen(ctx, &length, json);
    if (!encoded || !length || encoded[0] != '{' ||
        length > MAX_VIEW_JSON || interrupt(ctx, run))
        goto done;
    if (fputs("{\"type\":\"result\",\"value\":", stdout) != EOF &&
        fwrite(encoded, 1, length, stdout) == length &&
        fputs("}\n", stdout) != EOF && fflush(stdout) != EOF)
        code = 0;
done:
    if (encoded) JS_FreeCString(ctx, encoded);
    JS_FreeValue(ctx, json);
    JS_FreeValue(ctx, view);
    JS_FreeValue(ctx, render);
    JS_FreeValue(ctx, exports);
    JS_FreeValue(ctx, executed);
    JS_FreeValue(ctx, module);
    JS_FreeValue(ctx, input);
    return code;
}

static int run_worker(void)
{
    size_t source_length = 0, length = 0;
    int result = 1;
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 1;
#endif
    char *source = read_source(&source_length);
#ifdef KEYTUNE_VIEW_ONLY
    char *request = source ? read_line(MAX_VIEW_JSON, &length) : NULL;
#else
    char *request = source ? read_line(MAX_JSON, &length) : NULL;
#endif
    JSRuntime *runtime = request ? JS_NewRuntime() : NULL;
    if (runtime) {
        Run run = {monotonic_ms() + MAX_RUNTIME_MS, 0, 0, 0};
        JS_SetCanBlock(runtime, false);
        JS_SetMaxStackSize(runtime, 512 * 1024);
        JS_SetMemoryLimit(runtime, 16 * 1024 * 1024);
        JS_SetInterruptHandler(runtime, interrupt, &run);
        JS_SetModuleLoaderFunc(runtime, NULL, deny_import, NULL);
        JSContext *ctx = JS_NewContext(runtime);
        if (ctx) {
            JS_SetContextOpaque(ctx, &run);
            JSValue invocation = JS_ParseJSON(ctx, request, length, "<invocation>");
            if (JS_IsObject(invocation)) {
                JSValue mode = JS_GetPropertyStr(ctx, invocation, "mode");
                size_t mode_length = 0;
                const char *name = JS_IsString(mode) ? JS_ToCStringLen(ctx, &mode_length, mode) : NULL;
                if (name && mode_length == 4 && !memcmp(name, "view", 4) && length <= MAX_VIEW_JSON)
                    result = render_view(ctx, &run, source, source_length, invocation);
#ifndef KEYTUNE_VIEW_ONLY
                else if (JS_IsUndefined(mode))
                    result = run_plugin(runtime, ctx, &run, source, source_length, invocation);
#endif
                if (name) JS_FreeCString(ctx, name);
                JS_FreeValue(ctx, mode);
            }
            JS_FreeValue(ctx, invocation);
            JS_FreeContext(ctx);
        }
        JS_FreeRuntime(runtime);
    }
    free(request);
    free(source);
    if (result) {
        /* Do not leak arbitrary plugin exception strings or stacks to host logs. */
        fputs("{\"type\":\"error\",\"code\":\"plugin_failed\"}\n", stdout);
        fflush(stdout);
    }
    return result;
}


#ifdef _WIN32
/* The AppContainer worker uses only redirected pipes, not a Win32 console. */
int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command_line, int show)
{
    (void)instance;
    (void)previous;
    (void)show;
    /* No paths, environment variables, or command-line configuration. */
    return command_line && *command_line ? 1 : run_worker();
}
#else
int main(int argc, char **argv)
{
    (void)argv;
    return argc == 1 ? run_worker() : 1;
}
#endif
