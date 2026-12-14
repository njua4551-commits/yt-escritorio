use crate::extract::Media;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

// Shared by videos in the current app session. An idle, full buffer is not a
// bandwidth measurement, and one unusually fast read isn't enough to switch.
#[derive(Default)]
pub struct Bandwidth {
    transfers: VecDeque<(Instant, f64)>,
}

impl Bandwidth {
    const WINDOW: Duration = Duration::from_secs(30);

    fn observe(&mut self, now: Instant, rate: Option<f64>) {
        while self
            .transfers
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > Self::WINDOW)
        {
            self.transfers.pop_front();
        }
        if let Some(rate) = rate.filter(|r| *r > 0.) {
            self.transfers.push_back((now, rate));
        }
    }

    pub fn confirmed_kbps(&self, now: Instant) -> Option<f64> {
        let (mut fastest, mut confirmed) = (0.0_f64, 0.0_f64);
        for &(_, rate) in self
            .transfers
            .iter()
            .rev()
            .take_while(|(t, _)| now.duration_since(*t) <= Self::WINDOW)
        {
            confirmed = confirmed.max(fastest.min(rate));
            fastest = fastest.max(rate);
        }
        (confirmed > 0.).then_some(confirmed)
    }
}

struct Level {
    height: u32,
    kbps: Option<f64>,
}

pub(super) struct BufferSample {
    pub buffered: Option<f64>, // Seconds of media, independent of playback speed.
    pub kbps: Option<f64>,
    pub buffering: bool,
    pub idle: bool,
}

pub(super) struct AdaptiveQuality {
    levels: Vec<Level>,
    live: bool,
    last_sample: Instant,
    previous_buffer: Option<f64>,
    low_samples: u8,
    healthy_since: Option<Instant>,
    next_upgrade: Instant,
}

impl AdaptiveQuality {
    pub fn new(media: &Media, language: &str, now: Instant) -> Self {
        // Use the very same video and dub the player will load at each resolution.
        let mut levels: Vec<_> = media
            .heights()
            .into_iter()
            .filter_map(|cap| {
                let (video, audio) = media.pick(cap, language, |_| Some(true)).ok()?;
                let audio_kbps = audio.map_or(Some(0.), |f| f.bitrate_kbps);
                Some(Level {
                    height: video.height,
                    kbps: video.bitrate_kbps.zip(audio_kbps).map(|(v, a)| v + a),
                })
            })
            .collect();
        levels.sort_unstable_by_key(|l| l.height);
        levels.dedup_by_key(|l| l.height);
        Self::with_levels(levels, media.card.live, now)
    }

    fn with_levels(levels: Vec<Level>, live: bool, now: Instant) -> Self {
        Self {
            levels,
            live,
            last_sample: now,
            previous_buffer: None,
            low_samples: 0,
            healthy_since: None,
            next_upgrade: now,
        }
    }

    pub fn due(&self, now: Instant) -> bool {
        self.levels.len() > 1 && now.duration_since(self.last_sample) >= Duration::from_secs(1)
    }

    fn affordable(&self, cap: u32, budget_kbps: f64) -> Option<u32> {
        self.levels
            .iter()
            .rev()
            .find(|l| l.height <= cap && l.kbps.is_some_and(|need| need <= budget_kbps))
            .map(|l| l.height)
    }

    pub fn initial_height(&self, cap: u32, speed: f64, confirmed_kbps: Option<f64>) -> u32 {
        // Prefer HD on a cold start, but avoid opening an unusually expensive
        // track (e.g. 60 fps at double speed) before measuring the connection.
        let expensive = self
            .levels
            .iter()
            .rev()
            .find(|l| l.height <= cap.min(720))
            .and_then(|l| l.kbps)
            .is_some_and(|rate| rate * speed > 2500.);
        let cautious = cap.clamp(1, if self.live || expensive { 480 } else { 720 });
        let Some(rate) = confirmed_kbps else {
            return cautious;
        };
        if self.levels.iter().all(|l| l.kbps.is_none()) {
            return cautious;
        }
        self.affordable(cap, rate * 0.8 / speed)
            .or_else(|| self.levels.first().map(|l| l.height))
            .unwrap_or(cautious)
    }

    pub fn reset_buffer(&mut self, now: Instant) {
        self.last_sample = now;
        self.previous_buffer = None;
        self.low_samples = 0;
        self.healthy_since = None;
    }

    pub fn target(
        &mut self,
        now: Instant,
        current: u32,
        cap: u32,
        speed: f64,
        sample: BufferSample,
        bandwidth: &mut Bandwidth,
    ) -> Option<u32> {
        let elapsed = now.duration_since(self.last_sample).as_secs_f64();
        self.last_sample = now;
        let received = sample.kbps.filter(|r| *r > 0.);
        let current_rate = self.levels.iter().find(|l| l.height == current)?.kbps;
        // A fast refill can start and finish between ticks. mpv's averaged
        // cache-speed then includes idle time or even reads zero. A jump in
        // buffered media gives a conservative estimate for that interval.
        let refill = if sample.idle && !self.live && elapsed > 0. {
            sample
                .buffered
                .zip(self.previous_buffer)
                .zip(current_rate)
                .filter(|((cur, prev), _)| cur - prev > 2. * speed * elapsed)
                .map(|((cur, prev), rate)| (cur - prev) * rate / elapsed)
        } else {
            None
        };
        // A tail sample taken while idle can be far below even the bitrate
        // we're playing. Don't carry that underestimate into the next video.
        let transfer = received
            .filter(|rate| !sample.idle || current_rate.is_none_or(|need| *rate >= need * speed));
        bandwidth.observe(now, transfer.into_iter().chain(refill).reduce(f64::max));
        let draining = sample
            .buffered
            .zip(self.previous_buffer)
            .is_some_and(|(cur, prev)| cur + 0.25 * speed < prev);
        self.previous_buffer = sample.buffered;
        let insufficient_rate = sample
            .kbps
            .zip(current_rate)
            .is_some_and(|(rate, need)| rate < need * speed);
        let short = if self.live {
            0.65 * speed.min(1.5)
        } else if draining && insufficient_rate {
            // Allow time to open a lower bitrate stream before the old one runs dry.
            5. * speed
        } else {
            3. * speed
        };
        let short_on_data = !sample.idle
            && sample.buffered.is_some_and(|b| b < short)
            && (draining || insufficient_rate);
        if sample.buffering || short_on_data {
            self.healthy_since = None;
            self.low_samples = self.low_samples.saturating_add(1);
            if self.low_samples < 2 {
                return None;
            }
            let mut lower = self.levels.iter().rev().filter(|l| l.height < current);
            let adjacent = lower.next()?;
            let target = if let Some(rate) = received {
                std::iter::once(adjacent)
                    .chain(lower)
                    .find(|l| l.kbps.is_none_or(|need| need * speed <= rate * 0.8))
                    .unwrap_or(&self.levels[0])
            } else {
                adjacent
            };
            let height = target.height;
            bandwidth.transfers.clear();
            bandwidth.observe(now, received);
            self.next_upgrade = now + Duration::from_secs(24);
            self.reset_buffer(now);
            return Some(height);
        }

        self.low_samples = 0;
        let comfortable = if self.live {
            (1.2 * speed).min(1.5)
        } else {
            6. * speed
        };
        if !sample.buffered.is_some_and(|b| b >= comfortable) {
            self.healthy_since = None;
            return None;
        }
        let healthy_since = *self.healthy_since.get_or_insert(now);
        if now < self.next_upgrade
            || now.duration_since(healthy_since)
                < Duration::from_secs(if self.live { 10 } else { 3 })
            || (draining && !sample.idle)
        {
            return None;
        }
        let next = self
            .levels
            .iter()
            .find(|l| l.height > current && l.height <= cap)?;
        // Use two recent transfers to skip intermediate streams. When the cache is
        // full, mpv stops reading; an idle sample can't measure the link's speed.
        let height = if sample.kbps.is_some() && next.kbps.is_some() {
            let confirmed = bandwidth.confirmed_kbps(now)?;
            let rate = if sample.idle {
                confirmed
            } else {
                confirmed.min(received?)
            };
            self.affordable(cap, rate * 0.8 / speed)
                .filter(|h| *h > current)?
        } else {
            next.height
        };
        self.reset_buffer(now);
        Some(height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(live: bool, now: Instant) -> AdaptiveQuality {
        AdaptiveQuality::with_levels(
            [(240, 340.), (360, 710.), (480, 1370.), (720, 2760.)]
                .map(|(height, rate)| Level {
                    height,
                    kbps: Some(rate),
                })
                .into(),
            live,
            now,
        )
    }

    fn sample(buffer: f64, rate: f64) -> BufferSample {
        BufferSample {
            buffered: Some(buffer),
            kbps: Some(rate),
            buffering: false,
            idle: false,
        }
    }

    #[test]
    fn a_draining_buffer_triggers_a_downgrade_before_playback_stops() {
        let start = Instant::now();
        let mut q = levels(false, start);
        let mut bw = Bandwidth::default();
        for (n, buffer) in [6.4, 5.6, 4.8, 4.0].into_iter().enumerate() {
            let now = start + Duration::from_secs(n as u64 + 1);
            let choice = q.target(now, 720, 720, 1., sample(buffer, 530.), &mut bw);
            assert_eq!(choice, (n == 3).then_some(240));
        }
    }

    #[test]
    fn a_fast_link_with_a_full_cache_switches_directly_to_the_highest_fitting_track() {
        let start = Instant::now();
        let mut q = levels(false, start);
        let mut bw = Bandwidth::default();
        for n in 1..=4 {
            let idle = n > 2;
            let reading = BufferSample {
                idle,
                ..sample(14., if idle { 0. } else { 18_000. })
            };
            assert_eq!(
                q.target(
                    start + Duration::from_secs(n),
                    240,
                    720,
                    1.,
                    reading,
                    &mut bw
                ),
                (n == 4).then_some(720)
            );
        }
    }

    #[test]
    fn slow_link_drops_to_a_sustainable_track_and_does_not_bounce() {
        let start = Instant::now();
        let t = |n| start + Duration::from_secs(n);
        let mut q = levels(false, start);
        let mut bw = Bandwidth::default();
        assert_eq!(
            q.target(t(1), 480, 800, 1., sample(2., 530.), &mut bw),
            None
        );
        assert_eq!(
            q.target(t(2), 480, 800, 1., sample(1., 530.), &mut bw),
            Some(240)
        );
        for n in 3..55 {
            assert_eq!(
                q.target(t(n), 240, 800, 1., sample(10., 530.), &mut bw),
                None
            );
        }
        assert_eq!(
            q.target(t(55), 240, 800, 1., sample(14., 5000.), &mut bw),
            None
        );
        assert_eq!(
            q.target(t(56), 240, 800, 1., sample(14., 5000.), &mut bw),
            Some(720)
        );
        for n in 57..70 {
            let idle = BufferSample {
                idle: true,
                ..sample(14., 0.)
            };
            assert_eq!(q.target(t(n), 720, 800, 1., idle, &mut bw), None);
        }
        let next_video = levels(false, t(70));
        assert_eq!(
            next_video.initial_height(800, 1., bw.confirmed_kbps(t(70))),
            720
        );
        assert_eq!(
            next_video.initial_height(800, 2., bw.confirmed_kbps(t(70))),
            480
        );
        assert_eq!(
            next_video.initial_height(800, 1., bw.confirmed_kbps(t(90))),
            480
        );
    }

    #[test]
    fn quick_refills_between_ticks_recover_even_when_mpv_reports_zero() {
        let start = Instant::now();
        let mut q = levels(false, start);
        let mut bw = Bandwidth::default();
        for n in 1..=9 {
            let reading = BufferSample {
                idle: true,
                ..sample(15. - ((n + 5) % 7) as f64, 0.)
            };
            let height = q.target(
                start + Duration::from_secs(n),
                240,
                720,
                1.,
                reading,
                &mut bw,
            );
            assert_eq!(height, (n == 9).then_some(480));
        }
    }

    #[test]
    fn idle_tail_samples_do_not_force_the_next_video_down_to_240p() {
        let start = Instant::now();
        let mut q = levels(false, start);
        q.levels.last_mut().unwrap().kbps = Some(1400.);
        let mut bw = Bandwidth::default();
        for n in 1..=5 {
            let reading = BufferSample {
                idle: true,
                ..sample(15. - n as f64, 200.)
            };
            q.target(
                start + Duration::from_secs(n),
                720,
                768,
                1.,
                reading,
                &mut bw,
            );
        }
        let rate = bw.confirmed_kbps(start + Duration::from_secs(6));
        assert_eq!(q.initial_height(768, 1., rate), 720);
        assert_eq!(q.initial_height(768, 1., Some(530.)), 240);
    }

    #[test]
    fn live_streams_use_the_short_buffer_and_ignore_isolated_seeks_and_missing_data() {
        let start = Instant::now();
        let t = |n| start + Duration::from_secs(n);
        let mut q = levels(true, start);
        let mut bw = Bandwidth::default();
        let stall = || BufferSample {
            buffering: true,
            ..sample(0., 0.)
        };
        assert_eq!(q.target(t(1), 480, 720, 1., stall(), &mut bw), None);
        q.reset_buffer(t(2));
        assert_eq!(q.target(t(3), 480, 720, 1., stall(), &mut bw), None);
        for n in 4..18 {
            let unknown = BufferSample {
                buffered: None,
                kbps: None,
                buffering: false,
                idle: false,
            };
            assert_eq!(q.target(t(n), 480, 720, 1., unknown, &mut bw), None);
        }
        assert_eq!(q.target(t(18), 480, 720, 1., stall(), &mut bw), None);
        assert_eq!(q.target(t(19), 480, 720, 1., stall(), &mut bw), Some(360));
        for n in 20..44 {
            assert_eq!(
                q.target(t(n), 360, 400, 2., sample(1.8, 8000.), &mut bw),
                None
            );
        }
        assert_eq!(
            q.target(t(44), 360, 720, 2., sample(1.8, 8000.), &mut bw),
            Some(720)
        );
    }
}
