/* No executable path, commands, or profile grants may be specified by IPC.
 * The fixture target is test-only. The production target accepts only the
 * shipped view worker, copied to a fresh profile and protected by its exact SID. */
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <userenv.h>
#include <sddl.h>
#include <aclapi.h>
#include <objbase.h>
#include <wchar.h>
#include <string.h>
#include <stdio.h>

#ifdef KEYTUNE_PRODUCTION_VIEW
#define WORKER_NAME L"keytune-portable-view-worker.exe"
#define PROFILE_PREFIX L"KeyTune.Portable.View."
#define PROFILE_TITLE L"KeyTune Portable View"
#define PROFILE_DESCRIPTION L"Isolated portable plugin renderer"
#define ATTRIBUTE_COUNT 6
#else
#define WORKER_NAME L"keytune-portable-proof.exe"
#define PROFILE_PREFIX L"KeyTune.Portable.Fixture."
#define PROFILE_TITLE L"KeyTune Portable Fixture"
#define PROFILE_DESCRIPTION L"Test-only worker"
#define ATTRIBUTE_COUNT 4
#endif
#define PATH_SIZE 32768
#define MAX_WAIT_MS 4000
#define LAUNCHER_FAILURE 125

/* Only fixed numeric stages and OS error codes go to the trusted host. */
#define CHECKPOINT(number) do { stage = (number); SetLastError(ERROR_SUCCESS); } while (0)

#ifdef KEYTUNE_PRODUCTION_VIEW
static BOOL lacks_all_application_packages(HANDLE token) {
    DWORD size = 0;
    PSID all_apps = NULL;
    TOKEN_GROUPS *groups = NULL;
    BOOL ok = FALSE;
    GetTokenInformation(token, TokenGroups, NULL, 0, &size);
    if (GetLastError() != ERROR_INSUFFICIENT_BUFFER || !size || size > 65536 ||
        !ConvertStringSidToSidW(L"S-1-15-2-1", &all_apps))
        goto done;
    groups = HeapAlloc(GetProcessHeap(), 0, size);
    if (!groups || !GetTokenInformation(token, TokenGroups, groups, size, &size))
        goto done;
    for (DWORD i = 0; i < groups->GroupCount; ++i)
        if ((groups->Groups[i].Attributes & SE_GROUP_ENABLED) &&
            EqualSid(groups->Groups[i].Sid, all_apps)) {
            SetLastError(ERROR_ACCESS_DENIED);
            goto done;
        }
    ok = TRUE;
done:;
    DWORD error = GetLastError();
    if (groups) HeapFree(GetProcessHeap(), 0, groups);
    if (all_apps) LocalFree(all_apps);
    SetLastError(error);
    return ok;
}

static BOOL set_worker_acl(WCHAR *path, const WCHAR *container_sid) {
    HANDLE token = NULL;
    union {
        TOKEN_USER user;
        BYTE storage[sizeof(TOKEN_USER) + SECURITY_MAX_SID_SIZE];
    } caller;
    DWORD size = 0;
    LPWSTR owner_sid = NULL;
    WCHAR sddl[640];
    PSECURITY_DESCRIPTOR sd = NULL;
    PACL acl = NULL;
    BOOL present = FALSE, ignored = FALSE, ok = FALSE;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token) ||
        !GetTokenInformation(token, TokenUser, &caller, sizeof(caller), &size) ||
        !ConvertSidToStringSidW(caller.user.User.Sid, &owner_sid))
        goto done;
    int count = swprintf(sddl, ARRAYSIZE(sddl), L"D:P(A;;FA;;;SY)(A;;FA;;;%ls)(A;;FRFX;;;%ls)",
                         owner_sid, container_sid);
    if (count < 0 || (size_t)count >= ARRAYSIZE(sddl) ||
        !ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &sd, NULL) ||
        !GetSecurityDescriptorDacl(sd, &present, &acl, &ignored) || !present || !acl)
        goto done;
    DWORD result = SetNamedSecurityInfoW(path, SE_FILE_OBJECT,
        DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, NULL, NULL, acl, NULL);
    SetLastError(result);
    ok = result == ERROR_SUCCESS;
done:;
    DWORD error = GetLastError();
    if (sd) LocalFree(sd);
    if (owner_sid) LocalFree(owner_sid);
    if (token) CloseHandle(token);
    SetLastError(error);
    return ok;
}
#endif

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
#ifdef KEYTUNE_PRODUCTION_VIEW
    ok = ok && lacks_all_application_packages(token);
#endif
    DWORD error = GetLastError();
    if (token) CloseHandle(token);
    SetLastError(error);
    return ok;
}

static BOOL duplicate_std_handle(DWORD selector, HANDLE *result) {
    HANDLE original = GetStdHandle(selector), current = GetCurrentProcess();
    if (!original || original == INVALID_HANDLE_VALUE || GetFileType(original) != FILE_TYPE_PIPE) {
        SetLastError(ERROR_INVALID_HANDLE);
        return FALSE;
    }
    return DuplicateHandle(current, original, current, result, 0, TRUE, DUPLICATE_SAME_ACCESS);
}

static WCHAR worker[PATH_SIZE], command[PATH_SIZE + 4], windows_dir[PATH_SIZE];
static WCHAR environment[32767];
#ifdef KEYTUNE_PRODUCTION_VIEW
static WCHAR staged_worker[PATH_SIZE];
#endif

static BOOL add_environment(size_t *used, const WCHAR *key, const WCHAR *value, const WCHAR *suffix) {
    size_t key_len = wcslen(key), value_len = wcslen(value), suffix_len = wcslen(suffix);
    if (*used + key_len + value_len + suffix_len + 2 > ARRAYSIZE(environment)) {
        SetLastError(ERROR_BUFFER_OVERFLOW);
        return FALSE;
    }
    wcscpy(environment + *used, key);
    wcscat(environment + *used, value);
    wcscat(environment + *used, suffix);
    *used += key_len + value_len + suffix_len + 1;
    environment[*used] = L'\0';
    return TRUE;
}

int main(int argc, char **argv) {
    (void)argv;
    if (argc != 1) return LAUNCHER_FAILURE;
    GUID guid;
    WCHAR profile[80] = PROFILE_PREFIX;
    DWORD len = GetModuleFileNameW(NULL, worker, PATH_SIZE);
    WCHAR *leaf, *guid_text;
    size_t env_used = 0;
    LPWSTR sid_text = NULL, container_dir = NULL;
    DWORD exit_code = LAUNCHER_FAILURE, stage = 1, diagnostic_code;
    HRESULT profile_status;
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
#ifdef KEYTUNE_PRODUCTION_VIEW
    BOOL staged = FALSE, in_job = FALSE;
    HANDLE worker_lock = INVALID_HANDLE_VALUE;
    DWORD app_packages_policy = PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
    DWORD64 mitigations = PROCESS_CREATION_MITIGATION_POLICY_WIN32K_SYSTEM_CALL_DISABLE_ALWAYS_ON |
        PROCESS_CREATION_MITIGATION_POLICY_PROHIBIT_DYNAMIC_CODE_ALWAYS_ON;
#endif

    if (!len || len >= PATH_SIZE || FAILED(CoCreateGuid(&guid))) goto cleanup;
    leaf = wcsrchr(worker, L'\\');
    if (!leaf || (size_t)(leaf + 1 - worker) + ARRAYSIZE(WORKER_NAME) > PATH_SIZE) goto cleanup;
    wcscpy(leaf + 1, WORKER_NAME);

    /* A unique profile avoids accidentally reusing profile state across invocations. */
    guid_text = profile + wcslen(profile);
    if (!StringFromGUID2(&guid, guid_text, 39)) goto cleanup;
    /* The moniker accepts alphanumeric characters, dots and dashes, not GUID braces. */
    memmove(guid_text, guid_text + 1, 36 * sizeof(WCHAR));
    guid_text[36] = L'\0';
    CHECKPOINT(2);
    profile_status = CreateAppContainerProfile(profile, PROFILE_TITLE, PROFILE_DESCRIPTION,
                                               NULL, 0, &sid);
    if (FAILED(profile_status) || !sid) {
        SetLastError(FAILED(profile_status) ? (DWORD)profile_status : ERROR_INVALID_SID);
        goto cleanup;
    }
    profile_created = TRUE;
    capabilities.AppContainerSid = sid;

    CHECKPOINT(3);
    if (!duplicate_std_handle(STD_INPUT_HANDLE, &inherited[0])) goto cleanup;
    CHECKPOINT(4);
    if (!duplicate_std_handle(STD_OUTPUT_HANDLE, &inherited[1])) goto cleanup;
    CHECKPOINT(5);
    inherited[2] = CreateFileW(L"\\\\.\\NUL", GENERIC_WRITE, FILE_SHARE_WRITE | FILE_SHARE_READ,
                               &inherit, OPEN_EXISTING, 0, NULL);
    if (inherited[2] == INVALID_HANDLE_VALUE) goto cleanup;

    CHECKPOINT(6);
    job = CreateJobObjectW(NULL, NULL);
    if (!job) goto cleanup;
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE |
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_PROCESS_TIME;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.BasicLimitInformation.PerProcessUserTimeLimit.QuadPart = 25000000;  /* 2.5s CPU time */
    limits.ProcessMemoryLimit = 128u * 1024u * 1024u;
    CHECKPOINT(7);
    if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits, sizeof(limits)))
        goto cleanup;

    CHECKPOINT(8);
    InitializeProcThreadAttributeList(NULL, ATTRIBUTE_COUNT, 0, &attribute_size);
    if (!attribute_size) goto cleanup;
    start.lpAttributeList = HeapAlloc(GetProcessHeap(), 0, attribute_size);
    if (!start.lpAttributeList ||
        !InitializeProcThreadAttributeList(start.lpAttributeList, ATTRIBUTE_COUNT, 0, &attribute_size)) goto cleanup;
    attributes_initialized = TRUE;
    CHECKPOINT(9);
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                                   &capabilities, sizeof(capabilities), NULL, NULL)) goto cleanup;
    CHECKPOINT(10);
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                                   &child_policy, sizeof(child_policy), NULL, NULL)) goto cleanup;
    CHECKPOINT(11);
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                   &inherited, sizeof(inherited), NULL, NULL)) goto cleanup;
    CHECKPOINT(12);
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                                   &job, sizeof(job), NULL, NULL)) goto cleanup;

#ifdef KEYTUNE_PRODUCTION_VIEW
    CHECKPOINT(19);
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0,
            PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY, &app_packages_policy,
            sizeof(app_packages_policy), NULL, NULL)) goto cleanup;
    CHECKPOINT(20);
    if (!UpdateProcThreadAttribute(start.lpAttributeList, 0,
            PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &mitigations,
            sizeof(mitigations), NULL, NULL)) goto cleanup;
#endif

    start.StartupInfo.cb = sizeof(start);
    start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    start.StartupInfo.hStdInput = inherited[0];
    start.StartupInfo.hStdOutput = inherited[1];
    start.StartupInfo.hStdError = inherited[2];
    CHECKPOINT(13);
    if (!ConvertSidToStringSidW(sid, &sid_text)) goto cleanup;
    profile_status = GetAppContainerFolderPath(sid_text, &container_dir);
    if (FAILED(profile_status) || !container_dir || !*container_dir) {
        SetLastError(FAILED(profile_status) ? (DWORD)profile_status : ERROR_PATH_NOT_FOUND);
        goto cleanup;
    }
    len = GetSystemWindowsDirectoryW(windows_dir, PATH_SIZE);
    if (!len || len >= PATH_SIZE ||
        !add_environment(&env_used, L"LOCALAPPDATA=", container_dir, L"") ||
        !add_environment(&env_used, L"SystemRoot=", windows_dir, L"") ||
        !add_environment(&env_used, L"TEMP=", container_dir, L"\\Temp") ||
        !add_environment(&env_used, L"TMP=", container_dir, L"\\Temp")) goto cleanup;
#ifdef KEYTUNE_PRODUCTION_VIEW
    CHECKPOINT(21);
    DWORD attributes = GetFileAttributesW(worker);
    if (attributes == INVALID_FILE_ATTRIBUTES ||
        (attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)))
        goto cleanup;
    attributes = GetFileAttributesW(container_dir);
    if (attributes == INVALID_FILE_ATTRIBUTES || !(attributes & FILE_ATTRIBUTE_DIRECTORY) ||
        (attributes & FILE_ATTRIBUTE_REPARSE_POINT))
        goto cleanup;
    const int path_size = swprintf(staged_worker, ARRAYSIZE(staged_worker), L"%ls\\%ls",
                                   container_dir, WORKER_NAME);
    if (path_size < 0 || (size_t)path_size >= ARRAYSIZE(staged_worker) ||
        !CopyFileW(worker, staged_worker, TRUE))
        goto cleanup;
    staged = TRUE;
    if (!set_worker_acl(staged_worker, sid_text)) goto cleanup;
    worker_lock = CreateFileW(staged_worker, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING,
                              FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (worker_lock == INVALID_HANDLE_VALUE) goto cleanup;
    BY_HANDLE_FILE_INFORMATION staged_info;
    if (!GetFileInformationByHandle(worker_lock, &staged_info) ||
        (staged_info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)))
        goto cleanup;
    wcscpy(worker, staged_worker);
#endif
    command[0] = L'"';
    wcscpy(command + 1, worker);
    wcscat(command, L"\"");

    /* The JOB_LIST attaches atomically; harness cancellation cannot leave a
     * launched worker outside the kill-on-close job. */
    CHECKPOINT(14);
    if (!CreateProcessW(worker, command, NULL, NULL, TRUE,
                        CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT |
                        EXTENDED_STARTUPINFO_PRESENT, environment, container_dir,
                        &start.StartupInfo, &process)) goto cleanup;

    CHECKPOINT(15);
    if (!has_expected_token(process.hProcess, sid)) goto cleanup;
#ifdef KEYTUNE_PRODUCTION_VIEW
    CHECKPOINT(22);
    if (!IsProcessInJob(process.hProcess, job, &in_job) || !in_job) goto cleanup;
#endif
    CHECKPOINT(16);
    if (ResumeThread(process.hThread) != 1) goto cleanup;
    CHECKPOINT(17);
    DWORD wait_status = WaitForSingleObject(process.hProcess, MAX_WAIT_MS);
    if (wait_status == WAIT_TIMEOUT) SetLastError(WAIT_TIMEOUT);
    if (wait_status != WAIT_OBJECT_0) goto cleanup;
    CHECKPOINT(18);
    if (!GetExitCodeProcess(process.hProcess, &exit_code)) exit_code = LAUNCHER_FAILURE;

cleanup:
    diagnostic_code = GetLastError();
    if (exit_code != 0) {
        if (exit_code != LAUNCHER_FAILURE) diagnostic_code = exit_code;
        fprintf(stderr, "KTFS %lu %lu\n", (unsigned long)stage, (unsigned long)diagnostic_code);
        fflush(stderr);
    }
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
#ifdef KEYTUNE_PRODUCTION_VIEW
    if (worker_lock != INVALID_HANDLE_VALUE) CloseHandle(worker_lock);
    if (staged) DeleteFileW(staged_worker);
#endif
    if (container_dir) CoTaskMemFree(container_dir);
    if (sid_text) LocalFree(sid_text);
    if (sid) FreeSid(sid);
    if (profile_created) DeleteAppContainerProfile(profile);
    return (int)exit_code;
}
