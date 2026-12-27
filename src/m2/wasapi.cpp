#include "format.hpp"
#include "session.hpp"

#include <audioclient.h>
#include <avrt.h>
#include <mmdeviceapi.h>
#include <functiondiscoverykeys_devpkey.h>
#include <wrl/client.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

namespace {

using Microsoft::WRL::ComPtr;
using namespace m2;
using Mix = std::unique_ptr<WAVEFORMATEX, decltype(&CoTaskMemFree)>;
namespace fs = std::filesystem;
static_assert(AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY == 1 &&
              AUDCLNT_BUFFERFLAGS_SILENT == 2 && AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR == 4);

std::atomic<bool> cancelled{false};
// One bench run per process. Keep the wake event live through process exit
// so a console handler in flight cannot race CloseHandle during teardown.
HANDLE mute_event = nullptr;

BOOL WINAPI cancel(DWORD event) noexcept {
    if (event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT) {
        return FALSE;
    }
    cancelled.store(true);
    SetEvent(mute_event);
    return TRUE;
}

std::uint64_t now_ns() noexcept {
    using namespace std::chrono;
    return static_cast<std::uint64_t>(
        duration_cast<nanoseconds>(steady_clock::now().time_since_epoch()).count());
}

// Exceptions are confined to setup. No console, filesystem or allocation in
// the event loop. Never put a device name, path or audio in an error message.
struct Failure {
    const char* operation;
    HRESULT hr;
};

void check(HRESULT hr, const char* operation) {
    if (FAILED(hr)) {
        throw Failure{operation, hr};
    }
}

unsigned number(std::wstring_view text, unsigned limit) {
    unsigned value = 0;
    for (auto c : text) {
        if (c < L'0' || c > L'9' || value * 10ULL + (c - L'0') > limit) {
            return 0;
        }
        value = value * 10 + (c - L'0');
    }
    return value;
}

ComPtr<IMMDeviceCollection> enumerate(IMMDeviceEnumerator* api, EDataFlow flow, UINT& count) {
    ComPtr<IMMDeviceCollection> list;
    check(api->EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE, &list), "enumerate");
    check(list->GetCount(&count), "count");
    return list;
}

ComPtr<IAudioClient3> activate(IMMDevice* device) {
    DWORD state = 0;
    check(device->GetState(&state), "device state");
    if (state != DEVICE_STATE_ACTIVE) {
        throw Failure{"inactive endpoint", AUDCLNT_E_DEVICE_INVALIDATED};
    }
    ComPtr<IAudioClient3> client;
    check(device->Activate(__uuidof(IAudioClient3), CLSCTX_ALL, nullptr,
                           reinterpret_cast<void**>(client.GetAddressOf())), "activate");
    return client;
}

Mix mix_format(IAudioClient3* client) {
    WAVEFORMATEX* format = nullptr;
    check(client->GetMixFormat(&format), "mix format");
    return Mix(format, CoTaskMemFree);
}

// Query mix formats only. This path never initializes or starts a stream.
void inventory(IMMDeviceEnumerator* api, EDataFlow flow) {
    UINT count = 0, mono = 0, stereo = 0, failed = 0;
    auto list = enumerate(api, flow, count);
    for (UINT index = 0; index < count; ++index) {
        try {
            ComPtr<IMMDevice> device;
            check(list->Item(index, &device), "endpoint");
            auto mix = mix_format(activate(device.Get()).Get());
            if (supported(*mix)) {
                ++(mix->nChannels == 1 ? mono : stereo);
            }
        } catch (Failure) {
            ++failed;
        }
    }
    std::printf("%s active=%u mix_48k_float_mono=%u stereo=%u query_errors=%u\n",
                flow == eCapture ? "capture" : "render", count, mono, stereo, failed);
}

void display(const std::wstring& text) {
    DWORD written = 0;
    if (!WriteConsoleW(GetStdHandle(STD_OUTPUT_HANDLE), text.data(),
                       static_cast<DWORD>(text.size()), &written, nullptr) || written != text.size()) {
        throw Failure{"local console required", E_FAIL};
    }
}

std::wstring prompt(const wchar_t* message) {
    display(message);
    wchar_t input[64]{};
    DWORD read = 0;
    if (!ReadConsoleW(GetStdHandle(STD_INPUT_HANDLE), input, 63, &read, nullptr) ||
        !read || input[read - 1] != L'\n') {
        throw Failure{"interactive selection required", E_ABORT};
    }
    return std::wstring(input, std::wcscspn(input, L"\r\n"));
}

// Select from this snapshot, then retain the actual endpoint. No default
// endpoint, re-enumeration by index, persisted identifier or fallback.
ComPtr<IMMDevice> choose(IMMDeviceEnumerator* api, EDataFlow flow) {
    UINT count = 0;
    auto list = enumerate(api, flow, count);
    if (!count) {
        throw Failure{"no active endpoint", E_FAIL};
    }
    display(flow == eCapture ? L"Capture endpoints\n" : L"Render endpoints\n");
    std::vector<std::wstring> labels;
    for (UINT index = 0; index < count; ++index) {
        ComPtr<IMMDevice> device;
        ComPtr<IPropertyStore> properties;
        check(list->Item(index, &device), "endpoint");
        check(device->OpenPropertyStore(STGM_READ, &properties), "properties");
        PROPVARIANT value{};
        check(properties->GetValue(PKEY_Device_FriendlyName, &value), "endpoint name");
        std::wstring label = value.vt == VT_LPWSTR && value.pwszVal ? value.pwszVal : L"";
        PropVariantClear(&value);
        if (label.empty()) {
            throw Failure{"missing endpoint name", E_FAIL};
        }
        for (auto& c : label) {
            if (c < L' ') {
                c = L' ';
            }
        }
        display(std::to_wstring(index + 1) + L"  " + label + L"\n");
        labels.push_back(std::move(label));
    }
    const auto choice = number(prompt(L"Endpoint number (blank cancels): "), count);
    if (!choice) {
        throw Failure{"no selection", E_ABORT};
    }
    for (UINT i = 0; i < count; ++i) {
        if (i != choice - 1 && CompareStringOrdinal(labels[i].c_str(), -1,
                labels[choice - 1].c_str(), -1, TRUE) == CSTR_EQUAL) {
            throw Failure{"ambiguous endpoint name, use distinct Windows labels", E_INVALIDARG};
        }
    }
    ComPtr<IMMDevice> selected;
    check(list->Item(choice - 1, &selected), "selected endpoint");
    return selected;
}

struct Endpoint {
    // Reverse destruction order keeps the event valid until client release.
    std::unique_ptr<void, decltype(&CloseHandle)> event{
        CreateEventW(nullptr, FALSE, FALSE, nullptr), CloseHandle};
    ComPtr<IAudioClient3> client;
    unsigned channels = 0, buffer = 0, period = 0;

    explicit Endpoint(IMMDevice* device) : client(activate(device)) {
        if (!event) {
            throw Failure{"event creation", E_FAIL};
        }
        const auto mix = mix_format(client.Get());
        if (!supported(*mix)) {
            throw Failure{"48 kHz mono or stereo float required", AUDCLNT_E_UNSUPPORTED_FORMAT};
        }
        channels = mix->nChannels;
        check(client->Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK |
                                     AUDCLNT_STREAMFLAGS_NOPERSIST, 0, 0, mix.get(), nullptr),
              "shared stream");
        check(client->SetEventHandle(event.get()), "event handle");
        check(client->GetBufferSize(&buffer), "buffer capacity");
        WAVEFORMATEX* current = nullptr;
        check(client->GetCurrentSharedModeEnginePeriod(&current, &period), "engine period");
        Mix owned(current, CoTaskMemFree);
        if (current->nSamplesPerSec != 48000 || current->nChannels != channels ||
            period < 48 || period > buffer || buffer > Bridge::max_packet) {
            throw Failure{"unsupported engine format or period", E_INVALIDARG};
        }
    }

    std::uint64_t period_ns() const noexcept {
        return period * 1'000'000'000ULL / 48000;
    }
};

struct Wasapi final : Port {
    Endpoint input, output;
    ComPtr<IAudioCaptureClient> capture;
    ComPtr<IAudioRenderClient> render;

    Wasapi(IMMDevice* in, IMMDevice* out) : input(in), output(out) {
        if (input.channels != output.channels || output.buffer <= output.period) {
            throw Failure{"matching channels and positive render margin required", E_INVALIDARG};
        }
        check(input.client->GetService(IID_PPV_ARGS(&capture)), "capture service");
        check(output.client->GetService(IID_PPV_ARGS(&render)), "render service");
    }

    Error read(Packet& packet) noexcept override {
        BYTE* data = nullptr;
        DWORD flags = 0;
        const auto hr = capture->GetBuffer(&data, &packet.frames, &flags, &packet.position, nullptr);
        if (hr == AUDCLNT_S_BUFFER_EMPTY) {
            packet = {};
            return 0;
        }
        packet.data = data;
        packet.flags = flags;
        return hr;
    }
    Error release_input(unsigned frames) noexcept override {
        return capture->ReleaseBuffer(frames);
    }
    Error padding(unsigned& frames) noexcept override {
        return output.client->GetCurrentPadding(&frames);
    }
    Error write(unsigned frames, unsigned char*& data) noexcept override {
        return render->GetBuffer(frames, &data);
    }
    Error release_output(unsigned frames, bool silent) noexcept override {
        return render->ReleaseBuffer(frames, silent ? AUDCLNT_BUFFERFLAGS_SILENT : 0);
    }
};

bool stream(Wasapi& io, Session& session, unsigned seconds) noexcept {
    if (!session.start()) {
        return false;
    }
    const HANDLE events[] = {mute_event, io.input.event.get(), io.output.event.get()};
    unsigned char* preload = nullptr;
    auto error = io.write(io.output.buffer, preload);
    if (!error) {
        const bool missing = !preload;
        if (preload) {
            std::memset(preload, 0, io.output.buffer * io.output.channels * sizeof(float));
        }
        error = io.release_output(io.output.buffer, true);
        if (missing && !error) {
            error = static_cast<Port::Error>(E_POINTER);
        }
    }
    if (!error) {
        error = io.output.client->Start();
    }
    if (error) {
        session.fail(Side::render, Fault::device, error);
    } else if (const auto hr = io.input.client->Start(); FAILED(hr)) {
        session.fail(Side::capture, Fault::device, hr);
    } else {
        while (!cancelled.load()) {
            const auto wait = session.wait_ms();
            if (!wait) {
                break;
            }
            const auto result = WaitForMultipleObjects(3, events, FALSE, wait);
            if (cancelled.load() || result == WAIT_OBJECT_0) {
                break;
            }
            if (result == WAIT_TIMEOUT) {
                continue; // Recheck the absolute watchdog deadline.
            }
            if (result != WAIT_OBJECT_0 + 1 && result != WAIT_OBJECT_0 + 2) {
                session.fail(Side::duplex, Fault::device,
                             result == WAIT_FAILED ? HRESULT_FROM_WIN32(GetLastError()) : E_FAIL);
                break;
            }
            if (!session.service(result == WAIT_OBJECT_0 + 1) ||
                session.running_ns() >= seconds * 1'000'000'000ULL) {
                break;
            }
        }
    }

    // Latch mute before teardown. Always attempt both stops and flushes, even
    // on device invalidation. No logging or retry before output is stopped.
    session.stop();
    const auto close = [&](Side side, HRESULT hr) {
        if (FAILED(hr)) {
            session.fail(side, Fault::device, hr);
        }
    };
    close(Side::render, io.output.client->Stop());
    close(Side::capture, io.input.client->Stop());
    close(Side::render, io.output.client->Reset());
    close(Side::capture, io.input.client->Reset());
    return !cancelled.load() && session.bridge().fault() == Fault::none &&
           session.running_ns() >= seconds * 1'000'000'000ULL;
}

int bench(IMMDeviceEnumerator* api, unsigned block, unsigned seconds, const fs::path& directory) {
    if (directory.empty() || fs::exists(directory) ||
        (directory.has_parent_path() && !fs::is_directory(directory.parent_path()))) {
        throw Failure{"new directory with existing parent required", E_INVALIDARG};
    }
    DWORD mode = 0;
    if (!GetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), &mode) || !(mode & ENABLE_PROCESSED_INPUT) ||
        !SetConsoleCtrlHandler(nullptr, FALSE)) {
        throw Failure{"console with Ctrl+C handling required", E_FAIL};
    }
    display(L"Isolated wired bench only. No listeners. Verify clock, calibrated load, "
            L"independent limit, hard mute and watchdog.\n");
    auto in = choose(api, eCapture);
    auto out = choose(api, eRender);
    if (prompt(L"Type ARM to start. Ctrl+C or Ctrl+Break requests mute and stop: ") != L"ARM") {
        return 1;
    }
    Wasapi io(in.Get(), out.Get());
    const Route route{io.input.channels, block, seconds, io.input.buffer, io.output.buffer,
                      2 * std::max(io.input.period, io.output.period), io.input.period_ns(),
                      io.output.period_ns()};
    Session session(route, io, now_ns, cancelled);
    mute_event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!mute_event || !SetConsoleCtrlHandler(cancel, TRUE)) {
        throw Failure{"control handler", E_FAIL};
    }
    DWORD task = 0;
    HANDLE scheduler = AvSetMmThreadCharacteristicsW(L"Pro Audio", &task);
    if (!scheduler) {
        throw Failure{"MMCSS registration", HRESULT_FROM_WIN32(GetLastError())};
    }
    const bool complete = stream(io, session, seconds);
    AvRevertMmThreadCharacteristics(scheduler);
    // Drop services and clients before any potentially slow trace export,
    // including when a device was invalidated during Stop or Reset.
    io.render.Reset();
    io.capture.Reset();
    io.output.client.Reset();
    io.input.client.Reset();
    SetConsoleCtrlHandler(cancel, FALSE);
    const bool saved = session.trace().save(directory, "wasapi", session.running_ns(), session.bridge(),
                                           cancelled.load());
    std::printf("completed=%d fault=%s trace_saved=%d\n", complete, name(session.bridge().fault()), saved);
    return complete && saved ? 0 : 1;
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    const bool query = argc == 2 && std::wstring_view(argv[1]) == L"inventory";
    const bool run = argc == 6 && std::wstring_view(argv[1]) == L"run" &&
                     std::wstring_view(argv[5]) == L"--isolated-bench";
    const unsigned block = run ? number(argv[2], 96) : 0;
    const unsigned seconds = run ? number(argv[3], 3600) : 0;
    if (!query && (!run || (block != 48 && block != 96) || !seconds)) {
        std::fputs("Usage: anovahear-stream inventory\n"
                   "       anovahear-stream run <48|96> <1..3600 seconds> <new-dir> --isolated-bench\n",
                   stderr);
        return 2;
    }
    if (FAILED(CoInitializeEx(nullptr, COINIT_MULTITHREADED))) {
        return 1;
    }
    int status = 1;
    try {
        ComPtr<IMMDeviceEnumerator> api;
        check(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&api)),
              "audio enumerator");
        if (query) {
            inventory(api.Get(), eCapture);
            inventory(api.Get(), eRender);
            status = 0;
        } else {
            status = bench(api.Get(), block, seconds, argv[4]);
        }
    } catch (Failure error) {
        std::fprintf(stderr, "Stopped: %s (0x%08lX)\n", error.operation, static_cast<ULONG>(error.hr));
    } catch (...) {
        std::fputs("Stopped: configuration, memory or trace failure\n", stderr);
    }
    CoUninitialize();
    return status;
}
