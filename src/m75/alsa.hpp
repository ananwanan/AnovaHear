#pragma once

#include "route.hpp"

#include <alsa/asoundlib.h>
#include <poll.h>

namespace m75 {

// One local attempt. Keep both handles on the same thread and the independent
// disconnect open during selection, shutdown and any subsequent revalidation.
class Alsa final : public Device {
public:
    Alsa() noexcept = default;
    ~Alsa() noexcept override;
    Alsa(const Alsa&) = delete;
    Alsa& operator=(const Alsa&) = delete;

    bool open(const char* card_id, unsigned device, unsigned channels, unsigned period,
              Route& actual) noexcept;
#ifdef ANOVAHEAR_ALSA_TEST
    bool open_null(unsigned channels, unsigned period, Route& actual) noexcept;
#endif
    bool capture_mapped() const noexcept { return capture_mapped_; }
    bool playback_mapped() const noexcept { return playback_mapped_; }
    bool start() noexcept override;
    int read(std::int16_t* samples, unsigned frames) noexcept override;
    int write(const std::int16_t* samples, unsigned frames) noexcept override;
    int wait(bool want_write) noexcept override;
    bool drop() noexcept override;

private:
    bool prepare(unsigned channels, unsigned period, Route& actual) noexcept;
    snd_pcm_t* capture_ = nullptr;
    snd_pcm_t* playback_ = nullptr;
    pollfd descriptors_[2]{};
    bool capture_mapped_ = false, playback_mapped_ = false;
    unsigned until_start_ = 0;
    bool prepared_ = false, started_ = false, stopped_ = false;
};

} // namespace m75
