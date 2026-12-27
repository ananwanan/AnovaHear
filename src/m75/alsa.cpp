#include "alsa.hpp"

#include <algorithm>
#include <cerrno>
#include <cstdio>
#include <cstdlib>
#include <cstring>

namespace m75 {
namespace {

bool valid_id(const char* id) noexcept {
    // Require a symbolic ALSA card ID. Numeric indices can change on unplug.
    if (!id || !*id) {
        return false;
    }
    for (unsigned i = 0; id[i]; ++i) {
        const char c = id[i];
        if (i >= 15 || !(c == '_' || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
                         (i && c >= '0' && c <= '9'))) {
            return false;
        }
    }
    return true;
}

bool usb_card(int card, const char* id) noexcept {
    char name[32];
    std::snprintf(name, sizeof(name), "hw:%d", card);
    snd_ctl_t* ctl = nullptr;
    if (snd_ctl_open(&ctl, name, SND_CTL_NONBLOCK) < 0) {
        return false;
    }
    snd_ctl_card_info_t* info;
    snd_ctl_card_info_alloca(&info);
    const bool match = snd_ctl_type(ctl) == SND_CTL_TYPE_HW &&
        snd_ctl_card_info(ctl, info) >= 0 && snd_ctl_card_info_get_card(info) == card &&
        std::strcmp(snd_ctl_card_info_get_id(info), id) == 0 &&
        std::strcmp(snd_ctl_card_info_get_driver(info), "USB-Audio") == 0;
    snd_ctl_close(ctl);
    return match;
}

bool open_hw(snd_pcm_t*& pcm, int card, unsigned device, snd_pcm_stream_t direction) noexcept {
    // Pin subdevice zero on both sides. Reject configuration overrides that
    // insert a plugin, convert the format or resolve to another endpoint.
    char name[48];
    std::snprintf(name, sizeof(name), "hw:%d,%u,0", card, device);
    snd_pcm_t* handle = nullptr;
    if (snd_pcm_open(&handle, name, direction, SND_PCM_NONBLOCK) < 0) {
        return false;
    }
    pcm = handle;
    snd_pcm_info_t* info;
    snd_pcm_info_alloca(&info);
    return snd_pcm_type(pcm) == SND_PCM_TYPE_HW && snd_pcm_info(pcm, info) >= 0 &&
           snd_pcm_info_get_card(info) == card && snd_pcm_info_get_device(info) == device &&
           snd_pcm_info_get_subdevice(info) == 0 && snd_pcm_info_get_stream(info) == direction;
}

bool layout(snd_pcm_t* pcm, unsigned channels, bool& mapped) noexcept {
    // A missing map requires external marker verification. Never silently
    // remap a conflicting layout, swapped channels or phase inversion.
    auto* map = snd_pcm_get_chmap(pcm);
    mapped = map != nullptr;
    if (!map) {
        return true;
    }
    const bool match = map->channels == channels &&
        (channels == 1 ? map->pos[0] == SND_CHMAP_MONO || map->pos[0] == SND_CHMAP_FC
                       : map->pos[0] == SND_CHMAP_FL && map->pos[1] == SND_CHMAP_FR);
    std::free(map);
    return match;
}

bool configure(snd_pcm_t* pcm, unsigned channels, unsigned requested,
               Format& actual, bool& mapped, pollfd& descriptor) noexcept {
    snd_pcm_hw_params_t* hw;
    snd_pcm_hw_params_alloca(&hw);
    snd_pcm_uframes_t period = requested;
    if (snd_pcm_hw_params_any(pcm, hw) < 0 ||
        snd_pcm_hw_params_set_access(pcm, hw, SND_PCM_ACCESS_RW_INTERLEAVED) < 0 ||
        snd_pcm_hw_params_set_format(pcm, hw, SND_PCM_FORMAT_S16_LE) < 0 ||
        snd_pcm_hw_params_set_channels(pcm, hw, channels) < 0 ||
        snd_pcm_hw_params_set_rate(pcm, hw, 48000, 0) < 0 ||
        snd_pcm_hw_params_set_period_size_near(pcm, hw, &period, nullptr) < 0 ||
        period < 48 || period > 1024) {
        return false;
    }
    snd_pcm_uframes_t buffer = 4 * period;
    snd_pcm_format_t format;
    snd_pcm_access_t access;
    if (snd_pcm_hw_params_set_buffer_size_near(pcm, hw, &buffer) < 0 ||
        snd_pcm_hw_params(pcm, hw) < 0 || snd_pcm_hw_params_current(pcm, hw) < 0 ||
        snd_pcm_hw_params_get_access(hw, &access) < 0 || access != SND_PCM_ACCESS_RW_INTERLEAVED ||
        snd_pcm_hw_params_get_format(hw, &format) < 0 || format != SND_PCM_FORMAT_S16_LE ||
        snd_pcm_hw_params_get_rate(hw, &actual.rate, nullptr) < 0 || actual.rate != 48000 ||
        snd_pcm_hw_params_get_channels(hw, &actual.channels) < 0 || actual.channels != channels ||
        snd_pcm_hw_params_get_period_size(hw, &period, nullptr) < 0 ||
        period < 48 || period > 1024 ||
        snd_pcm_hw_params_get_buffer_size(hw, &buffer) < 0 ||
        buffer < 3 * period || buffer > 8192 || !layout(pcm, channels, mapped)) {
        return false;
    }
    actual.period = static_cast<unsigned>(period);
    actual.buffer = static_cast<unsigned>(buffer);

    // Explicit capture start. Playback cannot start on the first silent
    // period. Stop at XRUN instead of continuing with old ring contents.
    const auto start = snd_pcm_stream(pcm) == SND_PCM_STREAM_PLAYBACK ? 2 * period : buffer + 1;
    snd_pcm_sw_params_t* sw;
    snd_pcm_sw_params_alloca(&sw);
    snd_pcm_uframes_t threshold;
    return snd_pcm_sw_params_current(pcm, sw) >= 0 &&
           snd_pcm_sw_params_set_avail_min(pcm, sw, period) >= 0 &&
           snd_pcm_sw_params_set_start_threshold(pcm, sw, start) >= 0 &&
           snd_pcm_sw_params_set_stop_threshold(pcm, sw, buffer) >= 0 &&
           snd_pcm_sw_params(pcm, sw) >= 0 && snd_pcm_sw_params_current(pcm, sw) >= 0 &&
           snd_pcm_sw_params_get_start_threshold(sw, &threshold) >= 0 && threshold == start &&
           snd_pcm_sw_params_get_stop_threshold(sw, &threshold) >= 0 && threshold == buffer &&
           snd_pcm_prepare(pcm) >= 0 && snd_pcm_poll_descriptors_count(pcm) == 1 &&
           snd_pcm_poll_descriptors(pcm, &descriptor, 1) == 1;
}

// A partial positive transfer can hide a late fault or a failed device
// start. Check the observed state before using those frames as progress.
int checked(snd_pcm_t* pcm, snd_pcm_sframes_t frames, snd_pcm_state_t expected) noexcept {
    if (frames < 0 && frames != -EAGAIN) {
        return static_cast<int>(frames);
    }
    const auto state = snd_pcm_state(pcm);
    if (state != expected) {
        return state == SND_PCM_STATE_XRUN ? -EPIPE : -EIO;
    }
    return frames == -EAGAIN ? 0 : static_cast<int>(frames);
}

} // namespace

Alsa::~Alsa() noexcept {
    drop();
    if (playback_) {
        snd_pcm_close(playback_);
    }
    if (capture_) {
        snd_pcm_close(capture_);
    }
}

bool Alsa::open(const char* card_id, unsigned device, unsigned channels, unsigned period,
                Route& actual) noexcept {
    if (capture_ || playback_ || stopped_ || !valid_id(card_id) || device > 31 ||
        (channels != 1 && channels != 2) || period < 48 || period > 1024) {
        return false;
    }
    const int card = snd_card_get_index(card_id);
    return card >= 0 && usb_card(card, card_id) &&
           open_hw(capture_, card, device, SND_PCM_STREAM_CAPTURE) &&
           open_hw(playback_, card, device, SND_PCM_STREAM_PLAYBACK) &&
           usb_card(card, card_id) && prepare(channels, period, actual);
}

#ifdef ANOVAHEAR_ALSA_TEST
bool Alsa::open_null(unsigned channels, unsigned period, Route& actual) noexcept {
    // Test executable only. A private configuration prevents user-defined
    // aliases from redirecting this smoke test to a real endpoint.
    snd_config_t* config = nullptr;
    if (capture_ || playback_ || stopped_ || (channels != 1 && channels != 2) ||
        period < 48 || period > 1024 ||
        snd_config_load_string(&config, "pcm.fixture { type null }", 0) < 0) {
        return false;
    }
    const bool opened =
        snd_pcm_open_lconf(&capture_, "fixture", SND_PCM_STREAM_CAPTURE, SND_PCM_NONBLOCK, config) >= 0 &&
        snd_pcm_open_lconf(&playback_, "fixture", SND_PCM_STREAM_PLAYBACK, SND_PCM_NONBLOCK, config) >= 0;
    snd_config_delete(config);
    return opened && snd_pcm_type(capture_) == SND_PCM_TYPE_NULL &&
           snd_pcm_type(playback_) == SND_PCM_TYPE_NULL && prepare(channels, period, actual);
}
#endif

bool Alsa::prepare(unsigned channels, unsigned period, Route& actual) noexcept {
    Route negotiated{};
    if (SND_PCM_FORMAT_S16 != SND_PCM_FORMAT_S16_LE ||
        !configure(capture_, channels, period, negotiated.capture, capture_mapped_, descriptors_[0]) ||
        !configure(playback_, channels, period, negotiated.playback, playback_mapped_, descriptors_[1])) {
        return false;
    }
    actual = negotiated;
    until_start_ = 2 * actual.playback.period;
    prepared_ = true;
    return true;
}

bool Alsa::start() noexcept {
    if (!prepared_ || started_ || stopped_ ||
        snd_pcm_state(playback_) != SND_PCM_STATE_PREPARED || snd_pcm_start(capture_) < 0) {
        return false;
    }
    started_ = true;
    return true;
}

int Alsa::read(std::int16_t* samples, unsigned frames) noexcept {
    if (!started_ || stopped_ || !samples || !frames || frames > 1024) {
        return -EINVAL;
    }
    return checked(capture_, snd_pcm_readi(capture_, samples, frames), SND_PCM_STATE_RUNNING);
}

int Alsa::write(const std::int16_t* samples, unsigned frames) noexcept {
    if (!started_ || stopped_ || !samples || !frames || frames > 1024) {
        return -EINVAL;
    }
    const auto result = snd_pcm_writei(playback_, samples, frames);
    if (result > 0) {
        until_start_ -= std::min(until_start_, static_cast<unsigned>(result));
    }
    return checked(playback_, result, until_start_ ? SND_PCM_STATE_PREPARED : SND_PCM_STATE_RUNNING);
}

int Alsa::wait(bool want_write) noexcept {
    if (!started_ || stopped_) {
        return -EINVAL;
    }
    // Keep the playback fd in poll even without pending data. POLLERR and
    // POLLHUP are still delivered when ordinary readiness is disabled.
    pollfd events[]{descriptors_[0], descriptors_[1]};
    if (!want_write) {
        events[1].events = 0;
    }
    const int ready = poll(events, 2, 10);
    if (ready < 0) {
        return -errno;
    }
    if ((events[0].revents | events[1].revents) & (POLLHUP | POLLNVAL)) {
        return -ENODEV;
    }
    // The next service pass always tries read, but a starved output may
    // have no next write. Only playback can return -EPIPE from wait.
    return checked(playback_, ready, until_start_ ? SND_PCM_STATE_PREPARED : SND_PCM_STATE_RUNNING);
}

bool Alsa::drop() noexcept {
    if (stopped_) {
        return true;
    }
    stopped_ = true;
    if (!prepared_) {
        return true;
    }
    // Never drain on shutdown. Try both even if the first endpoint vanished.
    const int output = snd_pcm_drop(playback_);
    const int input = snd_pcm_drop(capture_);
    return output >= 0 && input >= 0;
}

} // namespace m75
