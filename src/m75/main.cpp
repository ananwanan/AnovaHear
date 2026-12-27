#include "alsa.hpp"
#include "duplex.hpp"

#include <charconv>
#include <csignal>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <sys/resource.h>
#include <unistd.h>

namespace {

volatile std::sig_atomic_t cancelled = 0;

extern "C" void request_stop(int) {
    cancelled = 1;
}

bool stop_requested() noexcept {
    return cancelled != 0;
}

bool number(const char* value, unsigned& result, unsigned low, unsigned high) {
    const auto end = value + std::strlen(value);
    const auto parsed = std::from_chars(value, end, result);
    return parsed.ec == std::errc{} && parsed.ptr == end && result >= low && result <= high;
}

void format(const char* name, m75::Format f, bool mapped) {
    std::cout << name << " S16_LE interleaved rate=" << f.rate
              << " channels=" << f.channels << " layout=" << (f.channels == 1 ? "mono" : "FL,FR")
              << " map=" << (mapped ? "driver" : "unreported")
              << " period=" << f.period << " buffer=" << f.buffer << '\n';
}

std::int64_t cpu_us(const rusage& usage) {
    return (usage.ru_utime.tv_sec + usage.ru_stime.tv_sec) * 1'000'000LL +
           usage.ru_utime.tv_usec + usage.ru_stime.tv_usec;
}

int run(int argc, char** argv) {
    unsigned device, channels, period, block, seconds;
    if ((argc != 8 && argc != 9) || std::strcmp(argv[1], "--isolated-load") ||
        !number(argv[3], device, 0, 31) || !number(argv[4], channels, 1, 2) ||
        !number(argv[5], period, 48, 1024) || !number(argv[6], block, 48, 96) ||
        (block != 48 && block != 96) || !number(argv[7], seconds, 1, 3600) ||
        (argc == 9 && std::strcmp(argv[8], "bypass") && std::strcmp(argv[8], "unity"))) {
        std::cerr << "Usage: anovahear-pi --isolated-load CARD_ID DEVICE CHANNELS PERIOD "
                     "BLOCK SECONDS [bypass|unity]\n";
        return 2;
    }
    const auto mode = argc == 9 && !std::strcmp(argv[8], "unity") ? m2::Mode::unity
                                                                  : m2::Mode::bypass;
    struct sigaction action{};
    action.sa_handler = request_stop;
    if (!isatty(STDIN_FILENO) || sigemptyset(&action.sa_mask) ||
        sigaction(SIGINT, &action, nullptr) || sigaction(SIGTERM, &action, nullptr) ||
        sigaction(SIGHUP, &action, nullptr)) {
        std::cerr << "Muted. Need an interactive terminal and stop handlers.\n";
        return 2;
    }

    m75::Alsa device_io;
    m75::Route route;
    if (!device_io.open(argv[2], device, channels, period, route) || !m75::supported(route)) {
        std::cerr << "Muted. Check selected USB hardware, duplex format and buffer limits.\n";
        return 1;
    }
    m75::Duplex session(device_io, route, block, mode, stop_requested);
    format("Capture", route.capture, device_io.capture_mapped());
    format("Playback", route.playback, device_io.playback_mapped());
    std::cout << "Muted. mode=" << (mode == m2::Mode::unity ? "unity" : "bypass")
              << " block=" << block << " seconds=" << seconds
              << "\nConfirm USB route and channel order, generated source, direct monitor off, "
                 "isolated load, independent limit and hard mute. No listener.\n"
                 "Type ARM to start or anything else to quit. Ctrl+C stops both streams.\n"
              << std::flush;
    char answer[8]{};
    if (stop_requested() || !std::cout || !std::cin.getline(answer, sizeof(answer)) ||
        std::cin.gcount() != 4 || std::strcmp(answer, "ARM")) {
        return 2;
    }

    rusage before{}, after{};
    if (getrusage(RUSAGE_SELF, &before)) {
        return 1;
    }
    const auto begin = m75::now_ns();
    const auto target = seconds * 1'000'000'000ULL;
    bool ok = session.arm(true, true);
    while (ok && session.running_ns() < target) {
        ok = session.service();
    }
    const bool stopped = session.stop();
    const auto elapsed = m75::now_ns() - begin;
    const bool measured = getrusage(RUSAGE_SELF, &after) == 0;
    std::cout << session.report() << '\n';
    if (measured && elapsed) {
        const auto cpu = cpu_us(after) - cpu_us(before);
        std::cout << "cpu_us=" << cpu << " wall_ns=" << elapsed
                  << " cpu_percent=" << 100000.0 * cpu / elapsed
                  << " peak_rss_kib=" << after.ru_maxrss << '\n';
    }
    std::cout << std::flush;
    return ok && stopped && measured && elapsed && !stop_requested() && std::cout ? 0 : 1;
}

} // namespace

int main(int argc, char** argv) try {
    return run(argc, argv);
} catch (...) {
    std::fputs("Bench run failed. Keep independent mute engaged.\n", stderr);
    return 1;
}
