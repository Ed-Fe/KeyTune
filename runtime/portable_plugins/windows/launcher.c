/* Experimental fixture launcher. No executable path, commands, or profile grants
 * may be specified by IPC. Do not ship this unpackaged proof as a plugin sandbox. */
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <userenv.h>
#include <objbase.h>
#include <wchar.h>
#include <string.h>

#define WORKER_NAME L"keytune-portable-proof.exe"
#define PATH_SIZE 32768
#define MAX_WAIT_MS 4000
#define LAUNCHER_FAILURE 125

static BOOL has_expected_token(HANDLE process, PSID expected) {
    HANDLE token = NULL;
    DWORD in_container = 0, size = 0;
    union {
        TOKEN_APPCONTAINER_INFORMATION info;
        BYTE storage[SECURITY_MAX_SID_SIZE + sizeof(TOKEN_APPCONTAINER_INFORMATION)];
    } actual;
    TOKEN_GROUPS caps = {0};
    BOOL ok = OpenProcessToken(process, TOKEN_QUERY, &token) &&
              GetTokenInformation(token, TokenIsAppContainer, &in_container, sizeof(in_container), &size) &&
              in_container &&
              GetTokenInformation(token, TokenAppContainerSid, &actual, sizeof(actual), &size) &&
              actual.info.TokenAppContainer && EqualSid(actual.info.TokenAppContainer, expected) &&
              GetTokenInformation(token, TokenCapabilities, &caps, sizeof(caps), &size) &&
              caps.GroupCount == 0;
    if (token) CloseHandle(token);
    return ok;
}

static BOOL duplicate_std_handle(DWORD selector, HANDLE *result) {
    HANDLE original = GetStdHandle(selector), current = GetCurrentProcess();
    if (!original || original == INVALID_HANDLE_VALUE || GetFileType(original) != FILE_TYPE_PIPE)
        return FALSE;
    return DuplicateHandle(current, original, current, result, 0, TRUE, DUPLICATE_SAME_ACCESS);
}

static WCHAR worker[PATH_SIZE], command[PATH_SIZE + 4], system_dir[PATH_SIZE];
static WCHAR environment[PATH_SIZE + 32];

int main(void) {
    GUID guid;
    WCHAR profile[80] = L"KeyTune.Portable.Fixture.";
    DWORD len = GetModuleFileNameW(NULL, worker, PATH_SIZE);
    WCHAR *leaf, *guid_text;
    DWORD system_len;
    DWORD exit_code = LAUNCHER_FAILURE;
    DWORD child_policy = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;
    PSID sid = NULL;
    HANDLE job = NULL;
    HANDLE inherited[3] = {NULL, NULL, NULL};
    PROCESS_INFORMATION process = {0};
    STARTUPINFOEXW start = {0};
    SECURITY_CAPABILITIES capabilities = {0};
    SECURITY_ATTRIBUTES inherit = {sizeof(inherit), NULL, TRUE};
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits = {0};
    SIZE_T attribute_size = 0;
    BOOL attributes_initialized = FALSE, profile_created = FALSE;

    if (!len || len >= PATH_SIZE || FAILED(CoCreateGuid(&guid))) goto cleanup;
    leaf = wcsrchr(worker, L'\\');
    if (!leaf || (size_t)(leaf + 1 - worker) + ARRAYSIZE(WORKER_NAME) > PATH_SIZE) goto cleanup;
    wcscpy(leaf + 1, WORKER_NAME);
    command[0] = L'"';
    wcscpy(command + 1, worker);
    wcscat(command, L"\"");

    /* A unique profile avoids accidentally reusing profile state across invocations. */
    guid_text = profile + wcslen(profile);
    if (!StringFromGUID2(&guid, guid_text, 39)) goto cleanup;
    /* The moniker accepts alphanumeric characters, dots and dashes, not GUID braces. */
    memmove(guid_text, guid_text + 1, 36 * sizeof(WCHAR));
    guid_text[36] = L'\0';
    if (FAILED(CreateAppContainerProfile(profile, L"KeyTune Portable Fixture", L"Test-only worker",
                                         NULL, 0, &sid)) || !sid) goto cleanup;
    profile_created = TRUE;
    capabilities.AppContainerSid = sid;

    if (!duplicate_std_handle(STD_INPUT_HANDLE, &inherited[0]) ||
        !duplicate_std_handle(STD_OUTPUT_HANDLE, &inherited[1])) goto cleanup;
    inherited[2] = CreateFileW(L"\\\\.\\NUL", GENERIC_WRITE, FILE_SHARE_WRITE | FILE_SHARE_READ,
                               &inherit, OPEN_EXISTING, 0, NULL);
    if (inherited[2] == INVALID_HANDLE_VALUE) goto cleanup;

    job = CreateJobObjectW(NULL, NULL);
    if (!job) goto cleanup;
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE |
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_PROCESS_TIME;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.BasicLimitInformation.PerProcessUserTimeLimit.QuadPart = 25000000;  /* 2.5s CPU time */
    limits.ProcessMemoryLimit = 128u * 1024u * 1024u;
    if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits, sizeof(limits)))
        goto cleanup;

    InitializeProcThreadAttributeList(NULL, 4, 0, &attribute_size);
    if (!attribute_size) goto cleanup;
    start.lpAttributeList = HeapAlloc(GetProcessHeap(), 0, attribute_size);
    if (!start.lpAttributeList ||
        !InitializeProcThreadAttributeList(start.lpAttributeList, 4, 0, &attribute_size)) goto cleanup;
    attributes_initialized = TRUE;
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                                   &capabilities, sizeof(capabilities), NULL, NULL) ||
        !UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                                   &child_policy, sizeof(child_policy), NULL, NULL) ||
        !UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                   &inherited, sizeof(inherited), NULL, NULL) ||
        !UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                                   &job, sizeof(job), NULL, NULL)) goto cleanup;

    start.StartupInfo.cb = sizeof(start);
    start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    start.StartupInfo.hStdInput = inherited[0];
    start.StartupInfo.hStdOutput = inherited[1];
    start.StartupInfo.hStdError = inherited[2];
    system_len = GetSystemDirectoryW(system_dir, PATH_SIZE);
    if (!system_len || system_len >= PATH_SIZE) goto cleanup;
    len = GetSystemWindowsDirectoryW(environment + 11, PATH_SIZE);
    if (!len || len >= PATH_SIZE) goto cleanup;
    memcpy(environment, L"SystemRoot=", 11 * sizeof(WCHAR)); /* zero-initialized double terminator */
    /* The JOB_LIST attaches atomically; harness cancellation cannot leave a
     * launched worker outside the kill-on-close job. */
    if (!CreateProcessW(worker, command, NULL, NULL, TRUE,
                        CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT |
                        EXTENDED_STARTUPINFO_PRESENT, environment, system_dir,
                        &start.StartupInfo, &process)) goto cleanup;

    if (!has_expected_token(process.hProcess, sid) ||
        ResumeThread(process.hThread) != 1) goto cleanup;
    if (WaitForSingleObject(process.hProcess, MAX_WAIT_MS) != WAIT_OBJECT_0 ||
        !GetExitCodeProcess(process.hProcess, &exit_code)) exit_code = LAUNCHER_FAILURE;

cleanup:
    if (process.hProcess && exit_code == LAUNCHER_FAILURE) {
        TerminateJobObject(job, LAUNCHER_FAILURE);
        WaitForSingleObject(process.hProcess, 100);
    }
    if (job) CloseHandle(job);
    if (process.hThread) CloseHandle(process.hThread);
    if (process.hProcess) CloseHandle(process.hProcess);
    for (unsigned i = 0; i < ARRAYSIZE(inherited); ++i)
        if (inherited[i] && inherited[i] != INVALID_HANDLE_VALUE) CloseHandle(inherited[i]);
    if (attributes_initialized) DeleteProcThreadAttributeList(start.lpAttributeList);
    if (start.lpAttributeList) HeapFree(GetProcessHeap(), 0, start.lpAttributeList);
    if (sid) FreeSid(sid);
    if (profile_created) DeleteAppContainerProfile(profile);
    return (int)exit_code;
}
