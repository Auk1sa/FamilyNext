// Family Next — 原生 Win32 版
// 构建：py -3.11 scripts/build_native.py

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0601
#endif
#include <windows.h>
#include <windowsx.h>
#include <shellapi.h>
#include <shlobj.h>
#include <tlhelp32.h>
#include <gdiplus.h>

#include <string>
#include <vector>
#include <deque>
#include <mutex>
#include <cstdarg>
#include <cstdio>
#include <cwchar>
#include <cctype>
#include <ctime>

// 内置 DLL 以 .incbin 方式链接进 exe（由构建脚本生成的 _payload.cpp 提供）

// ---------------------------------------------------------------- 常量
static const wchar_t* APP_NAME = L"Family Next";
static const wchar_t* APP_ID = L"FamilyNext";
static const wchar_t* APP_VER = L"V1.0";
static const wchar_t* DLL_NAME = L"SteamFamily.dll";
static const wchar_t* RUN_KEY = L"Software\\Microsoft\\Windows\\CurrentVersion\\Run";
static const wchar_t* REG_PATH = L"Software\\SteamFamilyUnlocker\\V2";

// 主题
static const COLORREF C_BG = RGB(0x0D, 0x11, 0x17);
static const COLORREF C_CARD = RGB(0x15, 0x1B, 0x23);
static const COLORREF C_STROKE = RGB(0x23, 0x2D, 0x3B);
static const COLORREF C_TEXT = RGB(0xE6, 0xED, 0xF5);
static const COLORREF C_MUTED = RGB(0x7A, 0x87, 0x98);
static const COLORREF C_DIM = RGB(0x49, 0x55, 0x65);
static const COLORREF C_ACCENT = RGB(0x4C, 0xC2, 0xFF);
static const COLORREF C_ACCENT_D = RGB(0x12, 0x22, 0x2E);
static const COLORREF C_TRACK = RGB(0x2A, 0x34, 0x41);

// ---------------------------------------------------------------- 配置
struct Config {
    std::wstring targets = L"steam.exe";
    int delayMs = 2000;
    int pollMs = 300;
    bool injectExisting = true;
    bool launchSteam = false;
    std::wstring steamPath;
    bool injectEnabled = true;
    std::wstring requireModule = L"steamclient64.dll";
    std::wstring readyPipe = L"\\\\.\\pipe\\SteamFamilyUnlockerV2";
    int readyTimeoutMs = 8000;
    bool autoEnableProtection = true;
    int shutdownTimeoutMs = 20000;
    bool forceKillSteam = false;
    std::wstring dllOverride;
};

static Config g_cfg;
static std::wstring g_dataDir;
static std::wstring g_exeDir;
static std::wstring g_dllPath;
static float g_s = 1.0f;
static HWND g_hwnd = nullptr;
static HWND g_logEdit = nullptr;
static bool g_hidden = false;
static bool g_restartBusy = false;
static bool g_steamRunning = false;
static bool g_updateBlocked = false;
static bool g_updateBusy = false;

static bool g_switch[3] = {true, false, false};
static bool g_switchDisabled[3] = {false, false, false};
static RECT g_switchRect[3];
static RECT g_btnRestart, g_btnOpenLog, g_logCard;

static std::mutex g_logMu;
static std::wstring g_logText;
static bool g_logDirty = true;

// ---------------------------------------------------------------- 小工具
static int S(int v) { return (int)(v * g_s + 0.5f); }

static std::wstring NormalizePath(const std::wstring& in) {
    std::wstring s;
    s.reserve(in.size());
    for (auto c : in) s += (c == L'/') ? L'\\' : c;
    while (s.size() > 3 && s.back() == L'\\') s.pop_back();
    return s;
}

static bool SamePath(const std::wstring& a, const std::wstring& b) {
    if (a.empty() || b.empty()) return false;
    return _wcsicmp(NormalizePath(a).c_str(), NormalizePath(b).c_str()) == 0;
}

static std::wstring Join(const std::wstring& a, const std::wstring& b) {
    if (a.empty()) return b;
    wchar_t last = a[a.size() - 1];
    if (last == L'\\' || last == L'/') return a + b;
    return a + L"\\" + b;
}

static bool FileExists(const std::wstring& p) {
    DWORD a = GetFileAttributesW(p.c_str());
    return a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY);
}

static std::wstring ExeDir() {
    wchar_t buf[MAX_PATH * 2];
    GetModuleFileNameW(nullptr, buf, MAX_PATH * 2);
    std::wstring s(buf);
    size_t p = s.find_last_of(L"\\/");
    return p == std::wstring::npos ? L"." : s.substr(0, p);
}

static void EnsureDir(const std::wstring& d) { CreateDirectoryW(d.c_str(), nullptr); }

static std::wstring DataDir() {
    if (!g_dataDir.empty()) return g_dataDir;
    wchar_t buf[MAX_PATH];
    if (SUCCEEDED(SHGetFolderPathW(nullptr, CSIDL_LOCAL_APPDATA | CSIDL_FLAG_CREATE,
                                   nullptr, 0, buf))) {
        g_dataDir = Join(buf, APP_ID);
    } else {
        g_dataDir = Join(ExeDir(), APP_ID);
    }
    EnsureDir(g_dataDir);
    return g_dataDir;
}

static std::wstring ConfigPath() { return Join(DataDir(), L"config.ini"); }
static std::wstring LogPath() { return Join(DataDir(), L"FamilyNext.log"); }

static std::string W2A(const std::wstring& w) {
    if (w.empty()) return std::string();
    int n = WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, 0);
    WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), &s[0], n, nullptr, nullptr);
    return s;
}

static std::wstring A2W(const std::string& a) {
    if (a.empty()) return std::wstring();
    int n = MultiByteToWideChar(CP_UTF8, 0, a.c_str(), (int)a.size(), nullptr, 0);
    std::wstring s(n, 0);
    MultiByteToWideChar(CP_UTF8, 0, a.c_str(), (int)a.size(), &s[0], n);
    return s;
}

static std::wstring Trim(const std::wstring& s) {
    size_t a = s.find_first_not_of(L" \t\r\n");
    if (a == std::wstring::npos) return L"";
    size_t b = s.find_last_not_of(L" \t\r\n");
    return s.substr(a, b - a + 1);
}

static std::wstring Lower(std::wstring s) {
    for (auto& c : s) c = towlower(c);
    return s;
}

// ---------------------------------------------------------------- 日志
static void LogRaw(const std::wstring& line);

static void Log(const wchar_t* fmt, ...) {
    wchar_t body[2048];
    va_list ap;
    va_start(ap, fmt);
    vswprintf(body, 2048, fmt, ap);
    va_end(ap);

    SYSTEMTIME st;
    GetLocalTime(&st);
    wchar_t line[2304];
    swprintf(line, 2304, L"%02d:%02d:%02d  %s", st.wHour, st.wMinute, st.wSecond, body);
    LogRaw(line);
}

static void LogRaw(const std::wstring& line) {
    {
        std::lock_guard<std::mutex> lk(g_logMu);
        g_logText += line;
        g_logText += L"\r\n";
        if (g_logText.size() > 40000) g_logText.erase(0, g_logText.size() - 30000);
        g_logDirty = true;
    }
    HANDLE h = CreateFileW(LogPath().c_str(), FILE_APPEND_DATA, FILE_SHARE_READ, nullptr,
                           OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) return;
    std::wstring stamp;
    SYSTEMTIME st;
    GetLocalTime(&st);
    wchar_t buf[64];
    swprintf(buf, 64, L"%04d-%02d-%02d ", st.wYear, st.wMonth, st.wDay);
    stamp = buf;
    std::wstring full = stamp + line + L"\r\n";
    std::string utf8 = W2A(full);
    DWORD wrote = 0;
    WriteFile(h, utf8.data(), (DWORD)utf8.size(), &wrote, nullptr);
    CloseHandle(h);
}

// ---------------------------------------------------------------- 配置文件
static void WriteDefaultConfig() {
    const wchar_t* tpl =
        L"[General]\r\n"
        L"; 进程启动后最少等多少毫秒再注入。配了 RequireModule 之后这一项会被忽略\r\n"
        L"DelayMs=2000\r\n"
        L"; 轮询间隔（毫秒），越小越容易抢在登录握手之前\r\n"
        L"PollMs=300\r\n"
        L"InjectExisting=true\r\n"
        L"LaunchSteamOnStart=false\r\n"
        L"SteamPath=\r\n"
        L"InjectEnabled=true\r\n"
        L"; 注入前要求目标进程已加载的模块（逗号分隔），留空 = 不等待\r\n"
        L"RequireModule=steamclient64.dll\r\n"
        L"; 注入后的就绪信号：DLL 建出这个管道\r\n"
        L"ReadyPipe=\\\\.\\pipe\\SteamFamilyUnlockerV2\r\n"
        L"ReadyTimeoutMs=8000\r\n"
        L"AutoEnableProtection=true\r\n"
        L"ShutdownTimeoutMs=20000\r\n"
        L"ForceKillSteam=false\r\n"
        L"Targets=steam.exe\r\n"
        L"DllOverride=\r\n";
    HANDLE h = CreateFileW(ConfigPath().c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS,
                           FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) return;
    std::string utf8 = W2A(tpl);
    DWORD wrote = 0;
    WriteFile(h, utf8.data(), (DWORD)utf8.size(), &wrote, nullptr);
    CloseHandle(h);
}

static int GetInt(const std::wstring& v, int def) {
    try { return v.empty() ? def : std::stoi(v); } catch (...) { return def; }
}

static bool GetBool(const std::wstring& v, bool def) {
    if (v.empty()) return def;
    std::wstring l = Lower(v);
    return l == L"1" || l == L"true" || l == L"yes" || l == L"on";
}

static void LoadConfig() {
    if (!FileExists(ConfigPath())) WriteDefaultConfig();
    HANDLE h = CreateFileW(ConfigPath().c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) return;
    std::string raw;
    char buf[4096];
    DWORD got = 0;
    while (ReadFile(h, buf, sizeof(buf), &got, nullptr) && got) raw.append(buf, got);
    CloseHandle(h);

    std::wstring text = A2W(raw);
    size_t pos = 0;
    while (pos < text.size()) {
        size_t e = text.find(L'\n', pos);
        if (e == std::wstring::npos) e = text.size();
        std::wstring line = Trim(text.substr(pos, e - pos));
        pos = e + 1;
        if (line.empty() || line[0] == L';' || line[0] == L'#' || line[0] == L'[') continue;
        size_t eq = line.find(L'=');
        if (eq == std::wstring::npos) continue;
        std::wstring k = Lower(Trim(line.substr(0, eq)));
        std::wstring v = Trim(line.substr(eq + 1));

        if (k == L"targets") g_cfg.targets = v.empty() ? L"steam.exe" : v;
        else if (k == L"delayms") g_cfg.delayMs = GetInt(v, 2000);
        else if (k == L"pollms") g_cfg.pollMs = GetInt(v, 300);
        else if (k == L"injectexisting") g_cfg.injectExisting = GetBool(v, true);
        else if (k == L"launchsteamonstart") g_cfg.launchSteam = GetBool(v, false);
        else if (k == L"steampath") g_cfg.steamPath = v;
        else if (k == L"injectenabled") g_cfg.injectEnabled = GetBool(v, true);
        else if (k == L"requiremodule") g_cfg.requireModule = v;
        else if (k == L"readypipe") g_cfg.readyPipe = v;
        else if (k == L"readytimeoutms") g_cfg.readyTimeoutMs = GetInt(v, 8000);
        else if (k == L"autoenableprotection") g_cfg.autoEnableProtection = GetBool(v, true);
        else if (k == L"shutdowntimeoutms") g_cfg.shutdownTimeoutMs = GetInt(v, 20000);
        else if (k == L"forcekillsteam") g_cfg.forceKillSteam = GetBool(v, false);
        else if (k == L"dlloverride") g_cfg.dllOverride = v;
    }
    if (g_cfg.pollMs < 100) g_cfg.pollMs = 100;
    if (g_cfg.targets.empty()) g_cfg.targets = L"steam.exe";
}

static void SaveInjectEnabled(bool on) {
    // 只改这一行，保留其余内容
    HANDLE h = CreateFileW(ConfigPath().c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    std::string raw;
    if (h != INVALID_HANDLE_VALUE) {
        char buf[4096];
        DWORD got = 0;
        while (ReadFile(h, buf, sizeof(buf), &got, nullptr) && got) raw.append(buf, got);
        CloseHandle(h);
    }
    std::wstring text = A2W(raw);
    std::wstring want = std::wstring(L"InjectEnabled=") + (on ? L"true" : L"false");
    std::wstring out;
    bool found = false;
    size_t pos = 0;
    while (pos < text.size()) {
        size_t e = text.find(L'\n', pos);
        if (e == std::wstring::npos) e = text.size();
        std::wstring line = text.substr(pos, e - pos);
        pos = e + 1;
        while (!line.empty() && (line.back() == L'\r')) line.pop_back();
        if (Lower(Trim(line)).rfind(L"injectenabled", 0) == 0) {
            out += want;
            found = true;
        } else {
            out += line;
        }
        out += L"\r\n";
    }
    if (!found) out += want + L"\r\n";

    HANDLE w = CreateFileW(ConfigPath().c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS,
                           FILE_ATTRIBUTE_NORMAL, nullptr);
    if (w == INVALID_HANDLE_VALUE) return;
    std::string utf8 = W2A(out);
    DWORD wrote = 0;
    WriteFile(w, utf8.data(), (DWORD)utf8.size(), &wrote, nullptr);
    CloseHandle(w);
}

// ---------------------------------------------------------------- 注册表
static bool RegGetDword(HKEY root, const wchar_t* path, const wchar_t* name, DWORD* out) {
    HKEY k;
    if (RegOpenKeyExW(root, path, 0, KEY_READ, &k) != ERROR_SUCCESS) return false;
    DWORD type = 0, size = sizeof(DWORD), val = 0;
    bool ok = RegQueryValueExW(k, name, nullptr, &type, (LPBYTE)&val, &size) == ERROR_SUCCESS;
    RegCloseKey(k);
    if (ok && out) *out = val;
    return ok;
}

static void EnsureRegistryState(bool forceProtection) {
    HKEY k;
    if (RegCreateKeyExW(HKEY_CURRENT_USER, REG_PATH, 0, nullptr, 0, KEY_READ | KEY_WRITE,
                        nullptr, &k, nullptr) != ERROR_SUCCESS)
        return;

    struct Item { const wchar_t* name; DWORD val; };
    const Item items[] = {
        {L"SchemaVersion", 2}, {L"LegacyImported", 1}, {L"SilentMode", 0},
        {L"ProtectionEnabled", 1}, {L"CustomNameEnabled", 0},
        {L"MinimizeToTray", 1}, {L"WindowScale", 1000},
    };
    std::wstring added;
    for (const auto& it : items) {
        DWORD cur = 0;
        DWORD size = sizeof(DWORD), type = 0;
        bool exists = RegQueryValueExW(k, it.name, nullptr, &type, (LPBYTE)&cur, &size) == ERROR_SUCCESS;
        if (!exists) {
            RegSetValueExW(k, it.name, 0, REG_DWORD, (const BYTE*)&it.val, sizeof(DWORD));
            added += std::wstring(L" ") + it.name;
        }
    }
    if (forceProtection) {
        DWORD cur = 1;
        DWORD size = sizeof(DWORD), type = 0;
        bool exists = RegQueryValueExW(k, L"ProtectionEnabled", nullptr, &type,
                                       (LPBYTE)&cur, &size) == ERROR_SUCCESS;
        if (exists && cur != 1) {
            DWORD one = 1;
            RegSetValueExW(k, L"ProtectionEnabled", 0, REG_DWORD, (const BYTE*)&one, sizeof(DWORD));
            added += L" ProtectionEnabled=1";
        }
    }
    RegCloseKey(k);
    if (!added.empty()) Log(L"已初始化 DLL 状态（%s ）", added.c_str());
}

static bool AutostartEnabled() {
    HKEY k;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_READ, &k) != ERROR_SUCCESS) return false;
    wchar_t buf[1024];
    DWORD size = sizeof(buf), type = 0;
    bool ok = RegQueryValueExW(k, APP_ID, nullptr, &type, (LPBYTE)buf, &size) == ERROR_SUCCESS;
    RegCloseKey(k);
    return ok;
}

static void SetAutostart(bool on) {
    HKEY k;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &k) != ERROR_SUCCESS) return;
    if (on) {
        wchar_t exe[MAX_PATH * 2];
        GetModuleFileNameW(nullptr, exe, MAX_PATH * 2);
        std::wstring cmd = std::wstring(L"\"") + exe + L"\" --startup";
        RegSetValueExW(k, APP_ID, 0, REG_SZ, (const BYTE*)cmd.c_str(),
                       (DWORD)((cmd.size() + 1) * sizeof(wchar_t)));
        Log(L"随 Steam 启动：已开启");
    } else {
        RegDeleteValueW(k, APP_ID);
        Log(L"随 Steam 启动：已关闭");
    }
    RegCloseKey(k);
}

// ---------------------------------------------------------------- 进程
struct ProcInfo { DWORD pid; std::wstring name; };

static std::vector<ProcInfo> ListProcesses() {
    std::vector<ProcInfo> out;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return out;
    PROCESSENTRY32W e;
    e.dwSize = sizeof(e);
    if (Process32FirstW(snap, &e)) {
        do {
            ProcInfo p;
            p.pid = e.th32ProcessID;
            p.name = Lower(e.szExeFile);
            out.push_back(p);
        } while (Process32NextW(snap, &e));
    }
    CloseHandle(snap);
    return out;
}

static std::vector<std::wstring> ListModules(DWORD pid) {
    std::vector<std::wstring> out;
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
    if (snap == INVALID_HANDLE_VALUE) return out;
    MODULEENTRY32W e;
    e.dwSize = sizeof(e);
    if (Module32FirstW(snap, &e)) {
        do { out.push_back(Lower(e.szModule)); } while (Module32NextW(snap, &e));
    }
    CloseHandle(snap);
    return out;
}

static bool HasModule(DWORD pid, const std::wstring& dll) {
    std::wstring want = Lower(dll);
    for (auto& m : ListModules(pid)) if (m == want) return true;
    return false;
}

static std::wstring ProcessImage(DWORD pid) {
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!h) return L"";
    wchar_t buf[MAX_PATH * 2];
    DWORD size = MAX_PATH * 2;
    std::wstring out;
    if (QueryFullProcessImageNameW(h, 0, buf, &size)) out = buf;
    CloseHandle(h);
    return out;
}

static ULONGLONG ProcessCreateTime(DWORD pid) {
    HANDLE h = OpenProcess(PROCESS_QUERY_INFORMATION, FALSE, pid);
    if (!h) return 0;
    FILETIME c, e, k, u;
    ULONGLONG r = 0;
    if (GetProcessTimes(h, &c, &e, &k, &u))
        r = ((ULONGLONG)c.dwHighDateTime << 32) | c.dwLowDateTime;
    CloseHandle(h);
    return r;
}

static bool TargetRunning() {
    std::wstring t = L";" + Lower(g_cfg.targets) + L";";
    for (auto& p : ListProcesses())
        if (t.find(L";" + p.name + L";") != std::wstring::npos) return true;
    return false;
}

// ---------------------------------------------------------------- 注入
static bool InjectDll(DWORD pid, const std::wstring& dll, std::wstring* msg) {
    if (!FileExists(dll)) { *msg = L"DLL 不存在"; return false; }

    HANDLE hp = OpenProcess(PROCESS_CREATE_THREAD | PROCESS_QUERY_INFORMATION |
                                PROCESS_VM_OPERATION | PROCESS_VM_WRITE | PROCESS_VM_READ,
                            FALSE, pid);
    if (!hp) {
        DWORD err = GetLastError();
        *msg = (err == 5) ? L"打开进程被拒绝（权限不足，可能需要以管理员身份运行）"
                          : L"OpenProcess 失败 " + std::to_wstring(err);
        return false;
    }

    HMODULE localK32 = GetModuleHandleW(L"kernel32.dll");
    FARPROC localLoad = GetProcAddress(localK32, "LoadLibraryW");

    ULONGLONG localBase = (ULONGLONG)localK32;
    ULONGLONG remoteBase = 0;
    {
        HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if (snap != INVALID_HANDLE_VALUE) {
            MODULEENTRY32W me;
            me.dwSize = sizeof(me);
            if (Module32FirstW(snap, &me)) {
                do {
                    if (Lower(me.szModule) == L"kernel32.dll") {
                        remoteBase = (ULONGLONG)me.modBaseAddr;
                        break;
                    }
                } while (Module32NextW(snap, &me));
            }
            CloseHandle(snap);
        }
    }
    if (!remoteBase) {
        CloseHandle(hp);
        *msg = L"无法获取目标进程 kernel32 基址";
        return false;
    }
    ULONGLONG startAddr = (ULONGLONG)localLoad + (remoteBase - localBase);

    size_t bytes = (dll.size() + 1) * sizeof(wchar_t);
    void* remote = VirtualAllocEx(hp, nullptr, bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (!remote) {
        CloseHandle(hp);
        *msg = L"VirtualAllocEx 失败";
        return false;
    }

    bool ok = false;
    if (WriteProcessMemory(hp, remote, dll.c_str(), bytes, nullptr)) {
        HANDLE th = CreateRemoteThread(hp, nullptr, 0, (LPTHREAD_START_ROUTINE)startAddr,
                                       remote, 0, nullptr);
        if (th) {
            WaitForSingleObject(th, 15000);
            DWORD code = 0;
            GetExitCodeThread(th, &code);
            CloseHandle(th);
            if (code == 0) {
                *msg = L"DLL 在目标进程内加载失败（位数不匹配或缺依赖）";
            } else {
                ok = true;
                wchar_t b[64];
                swprintf(b, 64, L"注入成功（0x%llX）", (unsigned long long)code);
                *msg = b;
            }
        } else {
            *msg = L"CreateRemoteThread 失败 " + std::to_wstring(GetLastError());
        }
    } else {
        *msg = L"WriteProcessMemory 失败";
    }
    VirtualFreeEx(hp, remote, 0, MEM_RELEASE);
    CloseHandle(hp);
    return ok;
}

// ---------------------------------------------------------------- 管道
static std::wstring PipeBase(const std::wstring& p) {
    if (p.empty()) return L"";
    std::wstring s;
    for (auto c : p) s += (c == L'/') ? L'\\' : c;
    std::wstring low = Lower(s);
    size_t i = low.rfind(L"pipe\\");
    if (i != std::wstring::npos) s = s.substr(i + 5);
    while (!s.empty() && s.front() == L'\\') s.erase(0, 1);
    while (!s.empty() && s.back() == L'\\') s.pop_back();
    return s;
}

static std::wstring PipeFull() {
    std::wstring b = PipeBase(g_cfg.readyPipe);
    return b.empty() ? L"" : (L"\\\\.\\pipe\\" + b);
}

static bool PipeExists(const std::wstring& full) {
    if (full.empty()) return false;
    HANDLE h = CreateFileW(full.c_str(), GENERIC_READ, 0, nullptr, OPEN_EXISTING, 0, nullptr);
    if (h == INVALID_HANDLE_VALUE) {
        DWORD e = GetLastError();
        return e == ERROR_PIPE_BUSY;
    }
    CloseHandle(h);
    return true;
}

// 协议：命令 + 空格 + 参数（参数必填），一行一条
static std::wstring PipeCall(const std::wstring& cmd, const std::wstring& arg, int timeoutMs) {
    std::wstring full = PipeFull();
    if (full.empty()) return L"";
    ULONGLONG deadline = GetTickCount64() + timeoutMs;
    HANDLE h = INVALID_HANDLE_VALUE;
    while (true) {
        h = CreateFileW(full.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
        if (h != INVALID_HANDLE_VALUE) break;
        if (GetLastError() == ERROR_PIPE_BUSY && GetTickCount64() < deadline) {
            WaitNamedPipeW(full.c_str(), 200);
            continue;
        }
        return L"";
    }

    std::wstring payload = cmd + L" " + arg;
    std::string utf8 = W2A(payload);
    DWORD wrote = 0;
    if (!WriteFile(h, utf8.data(), (DWORD)utf8.size(), &wrote, nullptr)) {
        CloseHandle(h);
        return L"";
    }

    std::string out;
    char buf[2048];
    while (GetTickCount64() < deadline) {
        DWORD avail = 0;
        if (PeekNamedPipe(h, nullptr, 0, nullptr, &avail, nullptr) && avail) {
            DWORD got = 0;
            DWORD n = avail < sizeof(buf) ? avail : sizeof(buf) - 1;
            if (ReadFile(h, buf, n, &got, nullptr) && got) {
                out.append(buf, got);
                if (out.find('\n') != std::string::npos) break;
            }
        }
        Sleep(20);
    }
    CloseHandle(h);
    std::wstring w = A2W(out);
    while (!w.empty() && (w.back() == L'\r' || w.back() == L'\n' || w.back() == L' ')) w.pop_back();
    return w;
}

static std::wstring EnsureProtection() {
    std::wstring st = PipeCall(L"GET_STATUS", L"1", 1500);
    if (st.empty()) {
        Log(L"状态查询无应答");
        return L"";
    }
    if (st.find(L"protection=1") != std::wstring::npos) return st;
    if (!g_cfg.autoEnableProtection) {
        Log(L"保护是关闭的（AutoEnableProtection=false，未自动开启）");
        return st;
    }
    PipeCall(L"SET_PROTECTION", L"1", 1500);
    Log(L"已自动开启保护");
    return st;
}

static bool WaitPipe(int timeoutMs) {
    std::wstring full = PipeFull();
    ULONGLONG deadline = GetTickCount64() + timeoutMs;
    while (true) {
        if (PipeExists(full)) return true;
        if (GetTickCount64() >= deadline) return false;
        Sleep(150);
    }
}

// ---------------------------------------------------------------- 注入流程
static bool TryInject(DWORD pid) {
    if (HasModule(pid, DLL_NAME)) {
        Log(L"PID %u 已处于解锁状态，跳过", pid);
        return true;
    }
    std::wstring msg;
    if (!InjectDll(pid, g_dllPath, &msg)) {
        Log(L"PID %u → %s", pid, msg.c_str());
        return false;
    }
    Sleep(300);
    if (!HasModule(pid, DLL_NAME)) {
        Log(L"PID %u → LoadLibrary 返回成功，但模块列表里没有该 DLL", pid);
        return false;
    }


    if (g_cfg.readyPipe.empty()) return true;
    if (WaitPipe(g_cfg.readyTimeoutMs)) {
        Log(L"已解锁 Steam（PID %u）", pid);
        EnsureProtection();
        return true;
    }
    Log(L"已注入（PID %u），但 hook 未确认 —— 点「重启 Steam」重来一次", pid);
    return true;
}

static std::wstring QuerySteamExe() {
    if (!g_cfg.steamPath.empty()) {
        std::wstring p = Join(g_cfg.steamPath, L"steam.exe");
        if (FileExists(p)) return p;
    }
    HKEY k;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Software\\Valve\\Steam", 0, KEY_READ, &k) == ERROR_SUCCESS) {
        wchar_t buf[MAX_PATH];
        DWORD size = sizeof(buf), type = 0;
        if (RegQueryValueExW(k, L"SteamPath", nullptr, &type, (LPBYTE)buf, &size) == ERROR_SUCCESS) {
            RegCloseKey(k);
            std::wstring p = NormalizePath(Join(buf, L"steam.exe"));
            if (FileExists(p)) return p;
        } else {
            RegCloseKey(k);
        }
    }
    const wchar_t* alts[] = {
        L"C:\\Program Files (x86)\\Steam\\steam.exe",
        L"C:\\Program Files\\Steam\\steam.exe",
    };
    for (auto a : alts) if (FileExists(a)) return a;
    return L"";
}

static std::vector<DWORD> SteamPids(const std::wstring& exe) {
    std::vector<DWORD> out;
    if (exe.empty()) return out;
    for (auto& p : ListProcesses()) {
        if (p.name != L"steam.exe") continue;
        std::wstring img = ProcessImage(p.pid);
        if (!img.empty() && SamePath(img, exe)) out.push_back(p.pid);
    }
    return out;
}

// ---------------------------------------------------------------- 工作线程
static volatile LONG g_stop = 0;
static std::vector<unsigned long long> g_handled;
static bool MarkHandled(unsigned long long key) {
    for (auto k : g_handled) if (k == key) return false;
    g_handled.push_back(key);
    if (g_handled.size() > 128) g_handled.erase(g_handled.begin());
    return true;
}
static bool g_waitLogged[64];
static DWORD g_waitPid[64];
static int g_waitCount = 0;

static bool ModuleMatched(DWORD pid) {
    if (g_cfg.requireModule.empty()) return true;
    std::wstring reqs = Lower(g_cfg.requireModule);
    auto want = [&](const std::wstring& mod) {
        size_t pos = 0;
        while (pos <= reqs.size()) {
            size_t c = reqs.find(L',', pos);
            if (c == std::wstring::npos) c = reqs.size();
            if (Trim(reqs.substr(pos, c - pos)) == mod) return true;
            pos = c + 1;
        }
        return false;
    };
    for (auto& m : ListModules(pid)) if (want(m)) return true;
    return false;
}

static DWORD WINAPI WatcherProc(LPVOID) {
    while (!g_stop) {
        if (!g_cfg.injectEnabled) { Sleep(g_cfg.pollMs); continue; }
        auto procs = ListProcesses();
        std::wstring t = L";" + Lower(g_cfg.targets) + L";";
        for (auto& p : procs) {
            if (t.find(L";" + p.name + L";") == std::wstring::npos) continue;
            ULONGLONG ct = ProcessCreateTime(p.pid);
            if (!ct) { Log(L"PID %u 取创建时间失败", p.pid); continue; }
            FILETIME ft;
            GetSystemTimeAsFileTime(&ft);
            ULONGLONG sysNow = ((ULONGLONG)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
            double ageMs = (double)(sysNow - ct) / 10000.0;
            // 配了 RequireModule 就以模块出现为准：DelayMs 会让注入拖到登录握手之后
            int minAge = g_cfg.requireModule.empty() ? g_cfg.delayMs : 0;
            if (!g_cfg.injectExisting || ageMs < 0 || ageMs < minAge) continue;

            // 模块门控：新进程要抢在登录握手之前注入，用高频轮询而不是等下一轮
            if (!g_cfg.requireModule.empty() && !ModuleMatched(p.pid)) {
                if (ageMs > 20000) continue;          // 已经跑了很久的进程，别耽误
                ULONGLONG t0 = GetTickCount64();
                bool got = false;
                while (!g_stop && GetTickCount64() - t0 < 15000) {
                    if (ModuleMatched(p.pid)) { got = true; break; }
                    Sleep(15);
                }
                if (!got) continue;
            }

            if (HasModule(p.pid, DLL_NAME)) {
                unsigned long long key = ((unsigned long long)p.pid << 40) ^ ct;
                if (MarkHandled(key)) Log(L"PID %u 已处于解锁状态，跳过", p.pid);
                continue;
            }
            if (TryInject(p.pid))
                MarkHandled(((unsigned long long)p.pid << 40) ^ ct);   // 注入过就不再重复提示
        }
        Sleep(g_cfg.pollMs);
    }
    return 0;
}

// 用 explorer 的令牌以普通用户身份启动，避免 Steam 继承管理员权限后不稳定
static bool RunAsUserCmd(const std::wstring& cmdline) {
    HWND shell = GetShellWindow();
    if (!shell) return false;
    DWORD pid = 0;
    GetWindowThreadProcessId(shell, &pid);
    if (!pid) return false;
    HANDLE hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!hp) return false;

    bool ok = false;
    HANDLE tok = nullptr;
    if (OpenProcessToken(hp, TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY, &tok)) {
        HANDLE dup = nullptr;
        if (DuplicateTokenEx(tok, TOKEN_ALL_ACCESS, nullptr, SecurityImpersonation,
                             TokenPrimary, &dup)) {
            STARTUPINFOW si;
            ZeroMemory(&si, sizeof(si));
            si.cb = sizeof(si);
            PROCESS_INFORMATION pi;
            ZeroMemory(&pi, sizeof(pi));
            std::wstring cmd = cmdline;
            std::vector<wchar_t> buf(cmd.begin(), cmd.end());
            buf.push_back(0);
            if (CreateProcessWithTokenW(dup, LOGON_WITH_PROFILE, nullptr, buf.data(),
                                        CREATE_NO_WINDOW, nullptr, nullptr, &si, &pi)) {
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                ok = true;
            }
            CloseHandle(dup);
        }
        CloseHandle(tok);
    }
    CloseHandle(hp);
    return ok;
}

static bool RunAsUser(const std::wstring& exe) {
    return RunAsUserCmd(L"\"" + exe + L"\"");
}

static void LaunchSteam(const std::wstring& exe) {
    if (IsUserAnAdmin() && RunAsUser(exe)) {
        return;
    }
    ShellExecuteW(nullptr, L"open", exe.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
}

static DWORD WINAPI RestartProc(LPVOID) {
    std::wstring exe = QuerySteamExe();
    if (exe.empty()) {
        Log(L"找不到 steam.exe，请在 config.ini 里填写 SteamPath");
        g_restartBusy = false;
        InvalidateRect(g_hwnd, nullptr, FALSE);
        return 0;
    }
    auto pids = SteamPids(exe);
    if (pids.empty()) {
        Log(L"Steam 没在运行，直接启动");
        LaunchSteam(exe);
        g_restartBusy = false;
        InvalidateRect(g_hwnd, nullptr, FALSE);
        return 0;
    }
    std::wstring list;
    for (auto p : pids) list += std::to_wstring(p) + L" ";
    Log(L"正在重启 Steam…");

    // Steam 若以普通权限运行，提权进程发的退出请求会被忽略，
    // 所以关闭命令也必须用普通权限发出去
    bool sent = false;
    if (IsUserAnAdmin()) {
        sent = RunAsUserCmd(L"\"" + exe + L"\" -shutdown");
    }
    if (!sent) {
        std::wstring cmd = L"\"" + exe + L"\" -shutdown";
        STARTUPINFOW si;
        ZeroMemory(&si, sizeof(si));
        si.cb = sizeof(si);
        PROCESS_INFORMATION pi;
        ZeroMemory(&pi, sizeof(pi));
        std::vector<wchar_t> buf(cmd.begin(), cmd.end());
        buf.push_back(0);
        if (CreateProcessW(nullptr, buf.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW,
                           nullptr, nullptr, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 15000);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
    }

    int waited = 0;
    while (waited < g_cfg.shutdownTimeoutMs) {
        if (SteamPids(exe).empty()) break;
        Sleep(250);
        waited += 250;
    }

    if (!SteamPids(exe).empty()) {
        if (!g_cfg.forceKillSteam) {
            Log(L"Steam 没退出，已中止（可能有游戏在运行）");
            g_restartBusy = false;
            InvalidateRect(g_hwnd, nullptr, FALSE);
            return 0;
        }
        for (auto p : SteamPids(exe)) {
            HANDLE h = OpenProcess(PROCESS_TERMINATE, FALSE, p);
            if (h) { TerminateProcess(h, 1); CloseHandle(h); }
        }
        Sleep(1000);
    }
    Sleep(1200);
    LaunchSteam(exe);
    Log(L"Steam 已重启");
    g_restartBusy = false;
    InvalidateRect(g_hwnd, nullptr, FALSE);
    return 0;
}


static std::wstring SteamCfgPath() {
    std::wstring exe = QuerySteamExe();
    if (exe.empty()) return L"";
    size_t p = exe.find_last_of(L'\\');
    if (p == std::wstring::npos) return L"";
    return exe.substr(0, p) + L"\\steam.cfg";
}

static bool WriteSteamCfg(bool on) {
    std::wstring target = SteamCfgPath();
    if (target.empty()) return false;
    if (on) {
        HANDLE fh = CreateFileW(target.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS,
                                FILE_ATTRIBUTE_NORMAL, nullptr);
        if (fh == INVALID_HANDLE_VALUE) return false;
        std::string body = "BootStrapperInhibitAll=Enable\r\nBootStrapperForceSelfUpdate=False\r\n";
        DWORD wrote = 0;
        WriteFile(fh, body.data(), (DWORD)body.size(), &wrote, nullptr);
        CloseHandle(fh);
        return true;
    }
    if (DeleteFileW(target.c_str())) return true;
    return GetLastError() == ERROR_FILE_NOT_FOUND;
}

static void RunElevated(const wchar_t* flag) {
    wchar_t exe[MAX_PATH * 2];
    GetModuleFileNameW(nullptr, exe, MAX_PATH * 2);
    ShellExecuteW(nullptr, L"runas", exe, flag, nullptr, SW_HIDE);
}

// ---------------------------------------------------------------- 界面绘制
static HFONT g_fTitle, g_fItem, g_fSmall, g_fTiny, g_fMono;
static HBRUSH g_bBg, g_bCard, g_bAccentD, g_bTrack, g_bAccent, g_bKnob, g_bEdit;

static ULONG_PTR g_gdiplusToken = 0;

// GDI 的 RoundRect/Ellipse 不做抗锯齿，圆角全是硬边；这里改用 GDI+ 平滑绘制
static void FillRoundAA(HDC dc, RECT r, int radius, COLORREF fill, COLORREF border, bool hasBorder) {
    using namespace Gdiplus;
    Graphics g(dc);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetPixelOffsetMode(PixelOffsetModeHalf);

    int d = radius * 2;
    if (d > r.bottom - r.top) d = r.bottom - r.top;
    if (d > r.right - r.left) d = r.right - r.left;
    if (d < 2) d = 2;

    GraphicsPath path;
    path.AddArc(r.left, r.top, d, d, 180, 90);
    path.AddArc(r.right - d - 1, r.top, d, d, 270, 90);
    path.AddArc(r.right - d - 1, r.bottom - d - 1, d, d, 0, 90);
    path.AddArc(r.left, r.bottom - d - 1, d, d, 90, 90);
    path.CloseFigure();

    SolidBrush br(Color(255, GetRValue(fill), GetGValue(fill), GetBValue(fill)));
    g.FillPath(&br, &path);
    if (hasBorder) {
        Pen pen(Color(255, GetRValue(border), GetGValue(border), GetBValue(border)), 1.0f);
        g.DrawPath(&pen, &path);
    }
}

static void FillEllipseAA(HDC dc, int x, int y, int w, int h, COLORREF c) {
    using namespace Gdiplus;
    Graphics g(dc);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetPixelOffsetMode(PixelOffsetModeHalf);
    SolidBrush br(Color(255, GetRValue(c), GetGValue(c), GetBValue(c)));
    g.FillEllipse(&br, x, y, w - 1, h - 1);
}

static void FillRound(HDC dc, RECT r, int radius, COLORREF fill, COLORREF border, bool hasBorder) {
    FillRoundAA(dc, r, radius, fill, border, hasBorder);
}

static void Text(HDC dc, const std::wstring& s, RECT r, HFONT f, COLORREF c, UINT fmt) {
    SelectObject(dc, f);
    SetTextColor(dc, c);
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, s.c_str(), (int)s.size(), &r, fmt);
}

static void DrawSwitch(HDC dc, int x, int y, bool on, bool enabled) {
    int w = S(44), h = S(23);
    COLORREF track = on ? C_ACCENT : (enabled ? C_TRACK : RGB(0x22, 0x2A, 0x35));
    FillRoundAA(dc, RECT{x, y, x + w, y + h}, h / 2, track, 0, false);

    int d = h - S(6);
    int kx = on ? x + w - d - S(3) : x + S(3);
    COLORREF knob = enabled ? RGB(0xFF, 0xFF, 0xFF) : RGB(0x8A, 0x93, 0x9F);
    FillEllipseAA(dc, kx, y + S(3), d, d, knob);
}

static void ComputeLayout(int W, int H) {
    int mx = S(24);
    int cardBottom = S(18) + S(62) + S(204);
    int ly = cardBottom + S(20);
    int bh = S(24);
    int bw = S(86);
    g_btnOpenLog = RECT{W - mx - bw, ly, W - mx, ly + bh};
    int rw = S(84);
    g_btnRestart = RECT{g_btnOpenLog.left - S(10) - rw, ly, g_btnOpenLog.left - S(10), ly + bh};
    int top = ly + bh + S(8);
    g_logCard = RECT{mx, top, W - mx, H - S(16)};
}

static void ApplyDarkTitlebar() {
    BOOL on = TRUE;
    HMODULE dwm = LoadLibraryW(L"dwmapi.dll");
    if (!dwm) return;
    typedef HRESULT(WINAPI * DwmFn)(HWND, DWORD, LPCVOID, DWORD);
    auto fn = (DwmFn)GetProcAddress(dwm, "DwmSetWindowAttribute");
    if (fn) {
        HRESULT h1 = fn(g_hwnd, 20, &on, sizeof(on));
        if (FAILED(h1)) h1 = fn(g_hwnd, 19, &on, sizeof(on));
        (void)h1;
        COLORREF cap = C_BG;
        fn(g_hwnd, 35, &cap, sizeof(cap));
        COLORREF txt = C_TEXT;
        fn(g_hwnd, 36, &txt, sizeof(txt));
    }
    if (HMODULE ut = LoadLibraryW(L"uxtheme.dll")) {
        typedef HRESULT(WINAPI * ThemeFn)(HWND, LPCWSTR, LPCWSTR);
        auto setTheme = (ThemeFn)GetProcAddress(ut, "SetWindowTheme");
        if (setTheme) setTheme(g_hwnd, L"DarkMode_Explorer", nullptr);
    }
}

static void PaintUI(HDC dc, int W, int H) {
    ComputeLayout(W, H);
    RECT full = {0, 0, W, H};
    FillRect(dc, &full, g_bBg);

    int mx = S(24), my = S(18);

    // ---- 头部
    RECT t1 = {mx, my + S(2), mx + S(420), my + S(26)};
    Text(dc, APP_NAME, t1, g_fTitle, C_TEXT, DT_LEFT | DT_SINGLELINE);
    RECT t2 = {mx, my + S(28), mx + S(420), my + S(46)};
    Text(dc, L"Steam 家庭库解锁", t2, g_fSmall, C_MUTED, DT_LEFT | DT_SINGLELINE);

    RECT vr = {W - mx - S(80), my + S(10), W - mx, my + S(30)};
    Text(dc, APP_VER, vr, g_fSmall, C_DIM, DT_RIGHT | DT_SINGLELINE);

    // ---- 卡片
    int cardY = my + S(62);
    RECT card = {mx, cardY, W - mx, cardY + S(204)};
    FillRound(dc, card, S(16), C_CARD, C_STROKE, true);

    const wchar_t* titles[3] = {L"解锁家庭库", L"随 Steam 启动解锁", L"禁止 Steam 更新"};
    const wchar_t* descs[3] = {
        L"注入内置 DLL，激活家庭共享库",
        L"开机后台守候，Steam 一起来就解锁",
        L"写入 steam.cfg，阻止客户端更新检查",
    };

    int rowH = S(68);
    for (int i = 0; i < 3; i++) {
        int ry = cardY + S(1) + i * rowH;
        RECT tr = {mx + S(18), ry + S(12), mx + S(420), ry + S(38)};
        Text(dc, titles[i], tr, g_fItem, g_switchDisabled[i] ? C_DIM : C_TEXT,
             DT_LEFT | DT_SINGLELINE);
        RECT dr = {mx + S(18), ry + S(38), mx + S(430), ry + S(58)};
        Text(dc, descs[i], dr, g_fSmall, g_switchDisabled[i] ? RGB(0x3B, 0x45, 0x53) : C_MUTED,
             DT_LEFT | DT_SINGLELINE);

        int sx = card.right - S(18) - S(44);
        int sy = ry + (rowH - S(23)) / 2;
        DrawSwitch(dc, sx, sy, g_switch[i], !g_switchDisabled[i]);
        g_switchRect[i] = RECT{sx, sy, sx + S(44), sy + S(23)};

        if (i < 2) {
            RECT sep = {mx + S(18), ry + rowH, card.right - S(18), ry + rowH + 1};
            HBRUSH sb = CreateSolidBrush(C_STROKE);
            FillRect(dc, &sep, sb);
            DeleteObject(sb);
        }
    }

    // ---- 日志标题行
    int ly = card.bottom + S(20);
    RECT lr = {mx, ly, mx + S(200), ly + S(24)};
    Text(dc, L"运行日志", lr, g_fSmall, C_MUTED, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

    // 日志卡片
    FillRound(dc, g_logCard, S(14), C_CARD, C_STROKE, true);

    Text(dc, L"打开日志文件", g_btnOpenLog, g_fTiny, C_DIM,
         DT_RIGHT | DT_VCENTER | DT_SINGLELINE);

    FillRound(dc, g_btnRestart, S(7), C_ACCENT_D, 0, false);
    Text(dc, g_restartBusy ? L"重启中…" : L"重启 Steam", g_btnRestart, g_fTiny, C_ACCENT,
         DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}

static void LayoutLogEdit(int W, int H) {
    if (!g_logEdit) return;
    ComputeLayout(W, H);
    int in = S(8);
    SetWindowPos(g_logEdit, nullptr, g_logCard.left + in, g_logCard.top + in,
                 (g_logCard.right - g_logCard.left) - in * 2,
                 (g_logCard.bottom - g_logCard.top) - in * 2, SWP_NOZORDER);
}

static void SyncLogEdit() {
    if (!g_logEdit) return;
    std::wstring copy;
    {
        std::lock_guard<std::mutex> lk(g_logMu);
        if (!g_logDirty) return;
        g_logDirty = false;
        copy = g_logText;
    }
    if (copy.empty()) copy = L"等待事件…\r\n";
    SendMessageW(g_logEdit, WM_SETREDRAW, FALSE, 0);
    SetWindowTextW(g_logEdit, copy.c_str());
    SendMessageW(g_logEdit, EM_SETSEL, (WPARAM)copy.size(), (LPARAM)copy.size());
    SendMessageW(g_logEdit, EM_SCROLLCARET, 0, 0);
    SendMessageW(g_logEdit, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(g_logEdit, nullptr, TRUE);
}

// ---------------------------------------------------------------- 托盘
#define WM_TRAY (WM_APP + 1)
static NOTIFYICONDATAW g_nid = {};

static HICON LoadAppIcon(int cx, int cy) {
    // 图标是编进 exe 的资源（native/app.rc + app.ico），这里按尺寸取
    HICON ic = (HICON)LoadImageW(GetModuleHandleW(nullptr), MAKEINTRESOURCEW(1), IMAGE_ICON,
                                 cx, cy, LR_DEFAULTCOLOR);
    return ic ? ic : LoadIconW(nullptr, IDI_APPLICATION);
}


static void ShowMenu() {
    HMENU m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, 1, L"显示主界面");
    AppendMenuW(m, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(m, MF_STRING, 3, L"打开日志");
    AppendMenuW(m, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(m, MF_STRING, 4, L"退出程序");

    POINT pt;
    GetCursorPos(&pt);
    SetForegroundWindow(g_hwnd);
    int cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, g_hwnd, nullptr);
    DestroyMenu(m);

    if (cmd == 1) {
        ShowWindow(g_hwnd, SW_SHOW);
        ShowWindow(g_hwnd, SW_RESTORE);
        SetForegroundWindow(g_hwnd);
    } else if (cmd == 3) {
        ShellExecuteW(nullptr, L"open", LogPath().c_str(), nullptr, nullptr, SW_SHOWNORMAL);
    } else if (cmd == 4) {
        InterlockedExchange(&g_stop, 1);
        Shell_NotifyIconW(NIM_DELETE, &g_nid);
        DestroyWindow(g_hwnd);
    }
}

// ---------------------------------------------------------------- 窗口过程
static void OnSwitchClick(int i) {
    if (g_switchDisabled[i]) return;
    bool on = !g_switch[i];
    g_switch[i] = on;

    if (i == 0) {
        g_cfg.injectEnabled = on;
        SaveInjectEnabled(on);
        g_switchDisabled[1] = !on;
        if (on) {
            EnsureRegistryState(true);
            Log(L"解锁：已开启");
            std::wstring t = L";" + Lower(g_cfg.targets) + L";";
            for (auto& p : ListProcesses())
                if (t.find(L";" + p.name + L";") != std::wstring::npos) TryInject(p.pid);
        } else {
            Log(L"解锁：已关闭（需重启 Steam 才完全卸载）");
        }
    } else if (i == 1) {
        SetAutostart(on);
    } else if (i == 2) {
        g_updateBusy = true;
        if (!WriteSteamCfg(on)) {
            DWORD err = GetLastError();
            Log(L"写入 steam.cfg 失败（%u），尝试以管理员身份执行", err);
            RunElevated(on ? L"--set-cfg 1" : L"--set-cfg 0");
            Sleep(900);
            std::wstring p = SteamCfgPath();
            bool now = !p.empty() && FileExists(p);
            if (now != on) {
                g_switch[2] = now;
                Log(L"仍未能修改 steam.cfg：请在 UAC 提示里允许，或以管理员身份运行");
            } else {
                Log(on ? L"已禁止 Steam 更新（下次启动 Steam 生效）"
                       : L"已恢复 Steam 更新（下次启动 Steam 生效）");
            }
        } else {
            Log(on ? L"已禁止 Steam 更新（下次启动 Steam 生效）"
                   : L"已恢复 Steam 更新（下次启动 Steam 生效）");
        }
        g_updateBusy = false;
    }
    InvalidateRect(g_hwnd, nullptr, FALSE);
}

static LRESULT CALLBACK WndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_CREATE: {
        g_logEdit = CreateWindowExW(0, L"EDIT", L"",
                                    WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_READONLY |
                                        WS_VSCROLL | ES_AUTOVSCROLL,
                                    0, 0, 10, 10, hwnd, (HMENU)100, nullptr, nullptr);
        SendMessageW(g_logEdit, WM_SETFONT, (WPARAM)g_fMono, TRUE);
        if (HMODULE ut = LoadLibraryW(L"uxtheme.dll")) {
            typedef HRESULT(WINAPI * ThemeFn)(HWND, LPCWSTR, LPCWSTR);
            auto setTheme = (ThemeFn)GetProcAddress(ut, "SetWindowTheme");
            if (setTheme) setTheme(g_logEdit, L"DarkMode_Explorer", nullptr);
        }
        return 0;
    }
    case WM_SIZE:
        LayoutLogEdit(LOWORD(lp), HIWORD(lp));
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(hwnd, &ps);
        RECT rc;
        GetClientRect(hwnd, &rc);
        HDC mem = CreateCompatibleDC(dc);
        HBITMAP bmp = CreateCompatibleBitmap(dc, rc.right, rc.bottom);
        HGDIOBJ old = SelectObject(mem, bmp);
        PaintUI(mem, rc.right, rc.bottom);
        BitBlt(dc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
        return 0;
    }
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLOREDIT: {
        HDC dc = (HDC)wp;
        SetTextColor(dc, RGB(0x8B, 0x99, 0xAC));
        SetBkColor(dc, C_CARD);
        return (LRESULT)g_bCard;
    }
    case WM_LBUTTONDOWN: {
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        for (int i = 0; i < 3; i++) {
            if (PtInRect(&g_switchRect[i], pt)) { OnSwitchClick(i); return 0; }
        }
        if (PtInRect(&g_btnRestart, pt) && !g_restartBusy) {
            g_restartBusy = true;
            InvalidateRect(hwnd, nullptr, FALSE);
            CreateThread(nullptr, 0, RestartProc, nullptr, 0, nullptr);
            return 0;
        }
        if (PtInRect(&g_btnOpenLog, pt)) {
            ShellExecuteW(nullptr, L"open", LogPath().c_str(), nullptr, nullptr, SW_SHOWNORMAL);
            return 0;
        }
        // 拖动窗口
        ReleaseCapture();
        SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
        return 0;
    }
    case WM_ACTIVATE:
        if (LOWORD(wp) == WA_ACTIVE) {
            static bool once = false;
            if (!once) { once = true; ApplyDarkTitlebar(); }
        }
        return 0;
    case WM_TIMER:
        if (wp == 1) {
            SyncLogEdit();
            bool running = TargetRunning();
            if (running != g_steamRunning) {
                g_steamRunning = running;
            }
        }
        return 0;
    case WM_CLOSE:
        ShowWindow(hwnd, SW_HIDE);
        return 0;
    case WM_DESTROY:
        KillTimer(hwnd, 1);
        PostQuitMessage(0);
        return 0;
    case WM_TRAY:
        if (LOWORD(lp) == WM_LBUTTONDBLCLK) {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        } else if (LOWORD(lp) == WM_RBUTTONUP) {
            ShowMenu();
        }
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

// ---------------------------------------------------------------- 准备 DLL
extern "C" const unsigned char kDllStart[];
extern "C" const unsigned char kDllEnd[];

static std::wstring ReleaseDll() {
    size_t size = (size_t)(kDllEnd - kDllStart);
    if (!size) return L"";

    std::wstring out = Join(DataDir(), DLL_NAME);
    WIN32_FILE_ATTRIBUTE_DATA fa;
    if (GetFileAttributesExW(out.c_str(), GetFileExInfoStandard, &fa)) {
        ULONGLONG have = ((ULONGLONG)fa.nFileSizeHigh << 32) | fa.nFileSizeLow;
        if (have == size) return out;      // 已经释放过，Steam 锁着也不用重写
    }
    HANDLE h = CreateFileW(out.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS,
                           FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h != INVALID_HANDLE_VALUE) {
        DWORD wrote = 0;
        WriteFile(h, kDllStart, (DWORD)size, &wrote, nullptr);
        CloseHandle(h);
    }
    return FileExists(out) ? out : L"";
}

// ---------------------------------------------------------------- 入口
static std::wstring g_dllBytesPath;  // 由外部 load 的数据

int WINAPI wWinMain(HINSTANCE hInst, HINSTANCE, PWSTR, int) {
    // DPI
    typedef HRESULT(WINAPI * SetDpiFn)(int);
    if (HMODULE sh = LoadLibraryW(L"shcore.dll")) {
        auto fn = (SetDpiFn)GetProcAddress(sh, "SetProcessDpiAwareness");
        if (fn) fn(1);
    }
    {
        HDC dc = GetDC(nullptr);
        g_s = GetDeviceCaps(dc, LOGPIXELSX) / 96.0f;
        ReleaseDC(nullptr, dc);
    }

    {
        Gdiplus::GdiplusStartupInput gsi;
        Gdiplus::GdiplusStartup(&g_gdiplusToken, &gsi, nullptr);
    }

    // 单实例
    CreateMutexW(nullptr, FALSE, L"Global\\FamilyNext");
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        MessageBoxW(nullptr, L"Family Next 已经在运行了（看系统托盘）", APP_NAME, MB_ICONINFORMATION);
        return 0;
    }

    // 参数
    bool startup = false;
    int setCfg = -1;
    {
        int argc = 0;
        LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
        for (int i = 1; i < argc; i++) {
            if (_wcsicmp(argv[i], L"--startup") == 0) startup = true;
            if (_wcsicmp(argv[i], L"--set-cfg") == 0 && i + 1 < argc)
                setCfg = _wtoi(argv[i + 1]);
        }
        LocalFree(argv);
    }

    EnsureDir(DataDir());
    LoadConfig();

    if (setCfg >= 0) {          // 提权辅助实例：只写 steam.cfg 就退出
        std::wstring p = SteamCfgPath();
        if (!p.empty()) WriteSteamCfg(setCfg == 1);
        return 0;
    }

    EnsureRegistryState(false);

    // 释放内置 DLL
    g_dllPath = ReleaseDll();
    if (g_dllPath.empty()) {
        if (!g_cfg.dllOverride.empty()) g_dllPath = g_cfg.dllOverride;
    }
    if (g_dllPath.empty()) {
        MessageBoxW(nullptr, L"内置 DLL 释放失败", APP_NAME, MB_ICONERROR);
        return 1;
    }

    // 字体
    g_fTitle = CreateFontW(-S(17), 0, 0, 0, FW_BOLD, 0, 0, 0, DEFAULT_CHARSET,
                           OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
                           DEFAULT_PITCH, L"Microsoft YaHei UI");
    g_fItem = CreateFontW(-S(13), 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, DEFAULT_CHARSET,
                          OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
                          DEFAULT_PITCH, L"Microsoft YaHei UI");
    g_fSmall = CreateFontW(-S(11), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                           OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
                           DEFAULT_PITCH, L"Microsoft YaHei UI");
    g_fTiny = CreateFontW(-S(10), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                          OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
                          DEFAULT_PITCH, L"Microsoft YaHei UI");
    g_fMono = CreateFontW(-S(11), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                          OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
                          FIXED_PITCH, L"Consolas");

    g_bBg = CreateSolidBrush(C_BG);
    g_bCard = CreateSolidBrush(C_CARD);
    g_bAccentD = CreateSolidBrush(C_ACCENT_D);
    g_bTrack = CreateSolidBrush(C_TRACK);
    g_bAccent = CreateSolidBrush(C_ACCENT);
    g_bKnob = CreateSolidBrush(RGB(255, 255, 255));
    g_bEdit = CreateSolidBrush(C_CARD);

    // 窗口类
    WNDCLASSEXW wc = {};
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = WndProc;
    wc.hInstance = hInst;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = L"FamilyNextWnd";
    wc.hbrBackground = g_bBg;
    RegisterClassExW(&wc);

    int cw = S(620), ch = S(536);
    DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    RECT wr = {0, 0, cw, ch};
    AdjustWindowRectEx(&wr, style, FALSE, 0);
    int ww = wr.right - wr.left, wh = wr.bottom - wr.top;
    int sw = GetSystemMetrics(SM_CXSCREEN), sh = GetSystemMetrics(SM_CYSCREEN);
    int wx = (sw - ww) / 2, wy = (sh - wh) / 2 - S(40);

    g_hwnd = CreateWindowExW(0, L"FamilyNextWnd", APP_NAME, style, wx, wy, ww, wh,
                             nullptr, nullptr, hInst, nullptr);
    if (!g_hwnd) return 1;

    SendMessageW(g_hwnd, WM_SETICON, ICON_BIG,
                 (LPARAM)LoadAppIcon(GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON)));
    SendMessageW(g_hwnd, WM_SETICON, ICON_SMALL,
                 (LPARAM)LoadAppIcon(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)));

    // 状态初值
    g_switch[0] = g_cfg.injectEnabled;
    g_switch[1] = AutostartEnabled();
    g_switch[2] = FileExists(Join(QuerySteamExe().substr(0, QuerySteamExe().find_last_of(L'\\')),
                                  L"steam.cfg"));
    g_switchDisabled[0] = false;
    g_switchDisabled[1] = !g_switch[0];
    g_switchDisabled[2] = false;

    // 托盘
    g_nid.cbSize = sizeof(g_nid);
    g_nid.hWnd = g_hwnd;
    g_nid.uID = 1;
    g_nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    g_nid.uCallbackMessage = WM_TRAY;
    g_nid.hIcon = LoadAppIcon(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
    lstrcpynW(g_nid.szTip, APP_NAME, 128);
    Shell_NotifyIconW(NIM_ADD, &g_nid);

    SetTimer(g_hwnd, 1, 300, nullptr);

    Log(L"%s %s 已启动（解锁=%s）", APP_NAME, APP_VER, g_cfg.injectEnabled ? L"开" : L"关");

    HANDLE wt = CreateThread(nullptr, 0, WatcherProc, nullptr, 0, nullptr);
    if (!wt) Log(L"监听线程创建失败（%u）", GetLastError());
    else CloseHandle(wt);

    if (startup) {
        ShowWindow(g_hwnd, SW_HIDE);
    } else {
        ShowWindow(g_hwnd, SW_SHOW);
        SetForegroundWindow(g_hwnd);
    }
    ApplyDarkTitlebar();

    MSG msg;
    while (GetMessageW(&msg, nullptr, 0, 0)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return 0;
}
