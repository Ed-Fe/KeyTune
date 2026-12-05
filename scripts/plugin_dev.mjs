#!/usr/bin/env node
// Trusted local fixtures only. This CLI is not a production sandbox.
import { open } from "node:fs/promises";
import { dirname, extname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { spawnSync } from "node:child_process";
import { isMainThread, parentPort, Worker, workerData } from "node:worker_threads";

const MAX_HTML = 512 * 1024;
const MAX_MANIFEST = 64 * 1024;
const MAX_CALLS = 32;
const MAX_ITEMS = 200;
const TIMEOUT_MS = 12_000;
const HTML_HELPER = fileURLToPath(new URL("plugin_dev_html.py", import.meta.url));
const OPERATIONS = ["search", "browse", "details"];

const HELP = `KeyTune plugin development console (Node 22+, Python 3.10+).
Run only code you trust. A plugin runs as local Node code, NOT in a security sandbox.
The supplied HTTP API serves only fixture files; the app/player are not used.

  node scripts/plugin_dev.mjs run --plugin <plugin.mjs> --source <id>
       --operation search --query <query> [--cursor <cursor>]
       --fixture <request-path> <file> [--fixture <request-path> <file> ...]
       [--status <request-path> <HTTP-code>] [--manifest <file>]

  Use --operation browse --category <id> or --operation details --item <id>.
  Routes may include an exact query; otherwise the path applies to all queries.

  node scripts/plugin_dev.mjs select --html <file> --selector <CSS>
       [--field title=text] [--field link=attr:href] [--limit <1..200>]

Returns JSON and never tries live HTTP or playback. Diagnostics omit request URLs,
queries, selector values and arbitrary plugin exception text.
`;

class DevError extends Error {
    constructor(code, message) {
        super(message);
        this.code = code;
    }
}
function fail(code, message) {
    throw new DevError(code, message);
}

function parseArgs(args) {
    const command = args[0];
    if (command !== "run" && command !== "select") fail("USAGE", "Use run or select.");
    const single = command === "run"
        ? new Set(["plugin", "source", "operation", "query", "category", "item", "cursor", "manifest"])
        : new Set(["html", "selector", "limit"]);
    const result = { command, fixtures: [], statuses: [], fields: [] };
    for (let i = 1; i < args.length; i++) {
        const option = args[i].match(/^--([a-z]+)$/)?.[1];
        const read = () => {
            const value = args[++i];
            if (value === undefined || value.startsWith("--")) fail("USAGE", "Missing option value.");
            return value;
        };
        if (single.has(option)) {
            if (Object.hasOwn(result, option)) fail("USAGE", "Duplicate option.");
            result[option] = read();
        } else if (command === "run" && option === "fixture") {
            result.fixtures.push([read(), read()]);
        } else if (command === "run" && option === "status") {
            result.statuses.push([read(), read()]);
        } else if (command === "select" && option === "field") {
            const field = /^([a-zA-Z][\w-]{0,31})=(text|attr:[a-zA-Z_][\w:-]{0,63})$/.exec(read());
            if (!field || result.fields.some(([name]) => name === field[1])) {
                fail("USAGE", "Use unique field names with name=text or name=attr:href.");
            }
            result.fields.push([field[1], field[2]]);
        } else {
            fail("USAGE", "Unknown option. Run with --help.");
        }
    }
    if (command === "select") {
        if (!result.html || !result.selector) fail("USAGE", "select requires --html and --selector.");
        if (result.limit && (!/^\d+$/.test(result.limit) || Number(result.limit) < 1 || Number(result.limit) > 200)) {
            fail("USAGE", "--limit must be an integer from 1 to 200.");
        }
        return result;
    }
    if (!result.plugin || !result.source || !OPERATIONS.includes(result.operation)) {
        fail("USAGE", "run requires --plugin, --source, and --operation search, browse or details.");
    }
    const needed = { search: "query", browse: "category", details: "item" }[result.operation];
    for (const key of ["query", "category", "item"]) {
        if (key === needed ? !result[key]?.trim() : Object.hasOwn(result, key)) {
            fail("USAGE", `Use --${needed} with ${result.operation}.`);
        }
    }
    if (result.operation === "details" && result.cursor !== undefined) {
        fail("USAGE", "details does not accept --cursor.");
    }
    if (result.fixtures.length > MAX_CALLS || result.statuses.length > MAX_CALLS) {
        fail("USAGE", "At most 32 fixture routes can be supplied.");
    }
    return result;
}

async function boundedText(file, limit, code, allowMissing = false) {
    let handle;
    try {
        handle = await open(file, "r");
        const info = await handle.stat();
        if (!info.isFile() || info.size > limit) fail(code, "Use a local file within the size limit.");
        const buffer = Buffer.alloc(limit + 1);
        let size = 0;
        while (size <= limit) {
            const { bytesRead } = await handle.read(buffer, size, buffer.length - size, null);
            if (bytesRead === 0) break;
            size += bytesRead;
        }
        if (size > limit) fail(code, "Local file exceeds the size limit.");
        return new TextDecoder("utf-8", { fatal: true }).decode(buffer.subarray(0, size));
    } catch (error) {
        if (error instanceof DevError) throw error;
        if (allowMissing && error?.code === "ENOENT") return null;
        fail(code, "Cannot read the local UTF-8 file.");
    } finally {
        await handle?.close();
    }
}

function httpsUrl(value) {
    if (typeof value !== "string" || value.length > 2048 || /[\u0000-\u0020\u007f\\]/.test(value)) return null;
    try {
        const url = new URL(value);
        return url.protocol === "https:" && !url.username && !url.password ? url : null;
    } catch {
        return null;
    }
}

async function loadManifest(options) {
    const base = dirname(resolve(options.plugin));
    let manifest;
    const candidates = options.manifest ? [resolve(options.manifest)]
        : ["keytune-plugin.json", "keytune-plugin.preview.json"].map(file => resolve(base, file));
    for (const candidate of candidates) {
        // Only fall back when the first path is absent, not when a real manifest is invalid.
        const contents = await boundedText(candidate, MAX_MANIFEST, "MANIFEST", !options.manifest);
        if (contents === null) continue;
        try {
            manifest = JSON.parse(contents);
        } catch {
            fail("MANIFEST", "The plugin manifest must be local UTF-8 JSON, at most 64 KiB.");
        }
        break;
    }
    if (manifest?.runtime !== "javascript" || !Array.isArray(manifest.network_origins)
        || !Array.isArray(manifest.permissions) || manifest.network_origins.length > MAX_CALLS
        || !Array.isArray(manifest.sources) || !manifest.sources.some(source =>
            source?.id === options.source && Array.isArray(source.operations) && source.operations.includes(options.operation))) {
        fail("MANIFEST", "Declare the JavaScript runtime, permissions, network origins, and requested source operation.");
    }
    const origins = new Set();
    for (const origin of manifest.network_origins) {
        const url = httpsUrl(origin);
        if (!url || url.origin !== origin) fail("MANIFEST", "Network origins must be exact canonical HTTPS origins.");
        origins.add(origin);
    }
    return { origins, permissions: new Set(manifest.permissions) };
}

function fixtureKey(value) {
    if (!value.startsWith("/") || value.startsWith("//") || /[\u0000-\u0020\u007f#\\]/.test(value)
        || value.length > 2048) fail("USAGE", "Fixture routes must be local request paths, with an optional exact query.");
    const dummy = new URL(value, "https://fixture.invalid");
    return dummy.pathname + dummy.search;
}

function readSelector(request) {
    if (typeof request?.html !== "string" || Buffer.byteLength(request.html) > MAX_HTML) {
        fail("HTML_INPUT", "HTML must be UTF-8 text, at most 512 KiB.");
    }
    if (typeof request.selector !== "string" || request.selector.length > 512
        || (request.limit !== undefined && (!Number.isInteger(request.limit) || request.limit < 1 || request.limit > MAX_ITEMS))) {
        fail("SELECTOR", "Use a CSS selector up to 512 characters and a limit from 1 to 200.");
    }
    const fields = request.fields ?? { text: "text" };
    if (!fields || typeof fields !== "object" || Array.isArray(fields) ||
        !Object.keys(fields).length || Object.keys(fields).length > 12 ||
        Object.entries(fields).some(([name, field]) => !/^[a-z][\w-]{0,31}$/i.test(name)
            || typeof field !== "string" || !/^(?:text|attr:[a-z_][\w:-]{0,63})$/i.test(field))) {
        fail("SELECTOR", "Use one to twelve named text or attr fields.");
    }
    const response = spawnSync(process.env.KEYTUNE_DEV_PYTHON || "python", [HTML_HELPER], {
        input: JSON.stringify({ html: request.html, selector: request.selector, fields, limit: request.limit ?? 50 }),
        encoding: "utf8", timeout: 3_000, maxBuffer: 4 * 1024 * 1024, windowsHide: true,
    });
    if (response.error?.code === "ENOENT") fail("PYTHON_MISSING", "Put Python on PATH or set KEYTUNE_DEV_PYTHON.");
    if (response.error || response.status !== 0) fail("HTML_FAILED", "The HTML parser did not complete within its limits.");
    let parsed;
    try {
        parsed = JSON.parse(response.stdout);
    } catch {
        fail("HTML_FAILED", "The HTML parser did not return valid JSON.");
    }
    if (!Array.isArray(parsed.items)) {
        // Don't include arbitrary document contents or selectors in an error.
        const known = /^(Invalid|Expected|Selector|Match|Select|HTML)/.test(parsed.error ?? "");
        fail("SELECTOR", known ? parsed.error : "Invalid or unsupported HTML selector.");
    }
    return parsed.items;
}

function validDisplay(value, maxLength) {
    return typeof value === "string" && value.trim().length > 0 && value.length <= maxLength;
}

function validateItem(item) {
    if (!item || typeof item !== "object" || Array.isArray(item) || !validDisplay(item.id, 128)
        || !validDisplay(item.title, 300) || !httpsUrl(item.pageUrl)) {
        fail("PLUGIN_RESULT", "Each result needs an id, title and HTTPS pageUrl.");
    }
    const output = { id: item.id, title: item.title, pageUrl: item.pageUrl };
    const optional = { author: 300, description: 4096 };
    for (const [name, limit] of Object.entries(optional)) {
        if (item[name] == null) continue;
        if (!validDisplay(item[name], limit)) fail("PLUGIN_RESULT", "Invalid optional result text.");
        output[name] = item[name];
    }
    if (item.thumbnailUrl != null) {
        if (!httpsUrl(item.thumbnailUrl)) fail("PLUGIN_RESULT", "thumbnailUrl must be HTTPS.");
        output.thumbnailUrl = item.thumbnailUrl;
    }
    if (item.durationMs != null) {
        if (!Number.isSafeInteger(item.durationMs) || item.durationMs < 0) {
            fail("PLUGIN_RESULT", "durationMs must be a nonnegative integer.");
        }
        output.durationMs = item.durationMs;
    }
    return output;
}

function validateListing(value) {
    if (!value || !Array.isArray(value.items) || value.items.length > MAX_ITEMS
        || (value.nextCursor != null && !validDisplay(value.nextCursor, 1024))) {
        fail("PLUGIN_RESULT", "Expected up to 200 items and a bounded optional nextCursor.");
    }
    const items = value.items.map(validateItem);
    if (new Set(items.map(item => item.id)).size !== items.length) {
        fail("PLUGIN_RESULT", "Result IDs must be unique within a page.");
    }
    return { items, nextCursor: value.nextCursor ?? null };
}

function mockApi(manifest, options, trace) {
    const files = new Map();
    const statuses = new Map();
    for (const [input, file] of options.fixtures) {
        const key = fixtureKey(input);
        if (files.has(key)) fail("USAGE", "Duplicate fixture route.");
        files.set(key, file);
    }
    for (const [input, raw] of options.statuses) {
        const key = fixtureKey(input);
        if (!/^\d{3}$/.test(raw) || Number(raw) < 200 || Number(raw) > 599 || statuses.has(key)) {
            fail("USAGE", "Use one HTTP status from 200 to 599 per route.");
        }
        statuses.set(key, Number(raw));
    }
    let calls = 0;
    const checkCalls = () => {
        if (++calls > MAX_CALLS) fail("CALL_LIMIT", "Maximum of 32 fixture/selector calls per operation.");
    };
    return Object.freeze({
        http: Object.freeze({
            async request({ url, method = "GET", body } = {}) {
                checkCalls();
                if (!manifest.permissions.has("network")) fail("PERMISSION", "The plugin has not declared network permission.");
                const parsed = httpsUrl(url);
                if (method !== "GET" || body != null || !parsed || !manifest.origins.has(parsed.origin)) {
                    fail("HTTP_DENIED", "Only GET to declared HTTPS origins is available in fixture mode.");
                }
                const exact = parsed.pathname + parsed.search;
                const file = files.get(exact) ?? files.get(parsed.pathname);
                const status = statuses.get(exact) ?? statuses.get(parsed.pathname);
                if (file === undefined && status === undefined) {
                    fail("FIXTURE_MISSING", "No local fixture for this request. Fixture mode never contacts a site.");
                }
                const code = status ?? 200;
                trace.push({ kind: "http", status: code });
                return { status: code, headers: {}, body: file ? await boundedText(file, MAX_HTML, "FIXTURE") : "" };
            },
        }),
        html: Object.freeze({
            async select(request) {
                checkCalls();
                const items = readSelector(request);
                trace.push({ kind: "selector", matches: items.length });
                return items;
            },
        }),
    });
}

async function runPlugin(options) {
    const trace = [];
    try {
        const plugin = resolve(options.plugin);
        if (extname(plugin) !== ".mjs") fail("PLUGIN_ENTRY", "Use a local .mjs entrypoint.");
        await boundedText(plugin, MAX_HTML, "PLUGIN_ENTRY");
        const manifest = await loadManifest(options);
        const api = mockApi(manifest, options, trace);
        const mod = await import(pathToFileURL(plugin).href);
        if (typeof mod.createPlugin !== "function") fail("PLUGIN_ENTRY", "Export createPlugin(api) from your entrypoint.");
        const source = (await mod.createPlugin(api))?.sources?.[options.source];
        const operation = source?.[options.operation];
        if (typeof operation !== "function") fail("PLUGIN_ENTRY", "The selected source does not export this operation.");
        const args = options.operation === "search" ? { query: options.query, cursor: options.cursor ?? null }
            : options.operation === "browse" ? { categoryId: options.category, cursor: options.cursor ?? null }
                : { itemId: options.item };
        if (Object.values(args).some(value => typeof value === "string" && value.length > 1024)) {
            fail("USAGE", "Query, category, item and cursor values are limited to 1024 characters.");
        }
        const output = await operation.call(source, args);
        const result = options.operation === "details" ? { item: validateItem(output) } : validateListing(output);
        const status = result.items?.length === 0
            ? trace.some(row => row.kind === "http" && row.status !== 200)
                ? "HTTP_STATUS" : "NO_MATCHES"
            : "OK";
        return { ok: status !== "HTTP_STATUS", status, result, trace, playback: "NOT_TESTED" };
    } catch (error) {
        const http = trace.findLast(row => row.kind === "http");
        const handled = error instanceof DevError ? error
            : http && http.status !== 200
                ? new DevError("HTTP_STATUS", "The fixture returned a non-success HTTP status.")
                : new DevError("PLUGIN_ERROR", "The plugin interrupted the operation. Its exception text is not included.");
        return { ok: false, status: handled.code, message: handled.message, trace, playback: "NOT_TESTED" };
    }
}

function runWorker(options) {
    // This is a deadline/diagnostics boundary, NOT a privilege boundary.
    return new Promise(resolveResult => {
        const worker = new Worker(new URL(import.meta.url), {
            workerData: options, stdout: true, stderr: true,
        });
        worker.stdout.resume();
        worker.stderr.resume();
        const finish = result => {
            clearTimeout(timer);
            resolveResult(result);
            void worker.terminate();
        };
        const abnormal = (status, message) => finish({ ok: false, status, message, trace: [], playback: "NOT_TESTED" });
        const timer = setTimeout(() => abnormal("PLUGIN_TIMEOUT", "The local plugin exceeded the 12-second deadline."), TIMEOUT_MS);
        worker.once("message", finish);
        worker.once("error", () => abnormal("PLUGIN_ERROR", "The local plugin worker failed."));
        worker.once("exit", () => abnormal("PLUGIN_ERROR", "The local plugin worker exited before returning a result."));
    });
}

if (!isMainThread) {
    // Prevent accidental live requests through the built-in Fetch API. Trusted
    // local Node modules are still able to use other OS access; this isn't isolation.
    globalThis.fetch = async () => fail("HTTP_DENIED", "Use api.http.request with a local fixture.");
    parentPort.postMessage(await runPlugin(workerData));
} else if (process.argv.length === 2 || process.argv.includes("--help") || process.argv.includes("-h")) {
    process.stdout.write(HELP);
} else {
    try {
        const options = parseArgs(process.argv.slice(2));
        let result;
        if (options.command === "select") {
            const html = await boundedText(options.html, MAX_HTML, "HTML_INPUT");
            const fields = options.fields.length ? Object.fromEntries(options.fields) : undefined;
            const items = readSelector({ html, selector: options.selector, fields, limit: Number(options.limit || 50) });
            result = { ok: true, status: items.length ? "OK" : "NO_MATCHES", matches: items.length, items };
        } else {
            result = await runWorker(options);
        }
        process.stdout.write(JSON.stringify(result, null, 2) + "\n");
        if (!result.ok) process.exitCode = 1;
    } catch (error) {
        const known = error instanceof DevError ? error : new DevError("DEV_ERROR", "The fixture tool could not finish.");
        process.stdout.write(JSON.stringify({ ok: false, status: known.code, message: known.message }) + "\n");
        process.exitCode = 1;
    }
}
