/// The loudest and quietest sample in each short slice of a track, which is
/// all a waveform needs. Built once per track and cached on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Peaks {
    pub sample_rate: f64,
    mins: Vec<f32>,
    maxs: Vec<f32>,
}

impl Peaks {
    pub const SAMPLES_PER_BUCKET: usize = 256;
    const MAGIC: &'static [u8; 4] = b"SPK1";

    pub fn new(sample_rate: f64, mins: Vec<f32>, maxs: Vec<f32>) -> Self {
        Self { sample_rate, mins, maxs }
    }

    pub fn mins(&self) -> &[f32] {
        &self.mins
    }

    pub fn maxs(&self) -> &[f32] {
        &self.maxs
    }

    pub fn count(&self) -> usize {
        self.mins.len()
    }

    pub fn buckets_per_second(&self) -> f64 {
        self.sample_rate / Self::SAMPLES_PER_BUCKET as f64
    }

    pub fn duration(&self) -> f64 {
        self.count() as f64 / self.buckets_per_second()
    }

    /// Min and max for `columns` equal slices of `start...end` seconds.
    /// A column with no audio under it gets (0, 0).
    pub fn columns(&self, start: f64, end: f64, columns: usize) -> Vec<(f32, f32)> {
        let count = self.count();
        if columns == 0 || !(end > start) || count == 0 {
            return vec![(0.0, 0.0); columns];
        }
        let per_column = (end - start) * self.buckets_per_second() / columns as f64;
        let origin = start * self.buckets_per_second();
        (0..columns)
            .map(|column| {
                let first = (origin + column as f64 * per_column).floor() as i64;
                let last = (first + 1).max((origin + (column + 1) as f64 * per_column).floor() as i64);
                let lower = first.max(0);
                let upper = last.min(count as i64);
                if lower >= upper {
                    return (0.0, 0.0);
                }
                let (lower, upper) = (lower as usize, upper as usize);
                let low = self.mins[lower..upper].iter().copied().fold(f32::INFINITY, f32::min);
                let high = self.maxs[lower..upper].iter().copied().fold(f32::NEG_INFINITY, f32::max);
                (low, high)
            })
            .collect()
    }

    // File format: "SPK1", sample rate (f64), bucket count (u32), then min/max f32 pairs. Little-endian.

    pub fn encoded(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(16 + self.count() * 8);
        data.extend_from_slice(Self::MAGIC);
        data.extend_from_slice(&self.sample_rate.to_le_bytes());
        data.extend_from_slice(&(self.count() as u32).to_le_bytes());
        for (min, max) in self.mins.iter().zip(&self.maxs) {
            data.extend_from_slice(&min.to_le_bytes());
            data.extend_from_slice(&max.to_le_bytes());
        }
        data
    }

    pub fn decode(bytes: &[u8]) -> Option<Peaks> {
        if bytes.len() < 16 || &bytes[0..4] != Self::MAGIC {
            return None;
        }
        let rate = f64::from_le_bytes(bytes[4..12].try_into().ok()?);
        let count = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
        if !(rate > 0.0) || bytes.len() != 16 + count * 8 {
            return None;
        }
        let mut mins = Vec::with_capacity(count);
        let mut maxs = Vec::with_capacity(count);
        for pair in bytes[16..].as_chunks::<8>().0 {
            let (min, max) = pair.split_at(4);
            mins.push(f32::from_le_bytes(min.try_into().ok()?));
            maxs.push(f32::from_le_bytes(max.try_into().ok()?));
        }
        Some(Peaks::new(rate, mins, maxs))
    }
}

/// Feeds audio in chunks, any length; channels are merged.
#[derive(Debug, Clone)]
pub struct PeaksBuilder {
    pub sample_rate: f64,
    mins: Vec<f32>,
    maxs: Vec<f32>,
    low: f32,
    high: f32,
    filled: usize,
}

impl PeaksBuilder {
    pub fn new(sample_rate: f64) -> Self {
        Self { sample_rate, mins: Vec::new(), maxs: Vec::new(), low: f32::INFINITY, high: f32::NEG_INFINITY, filled: 0 }
    }

    /// One slice per channel; the shortest sets how many frames are read.
    pub fn append<C: AsRef<[f32]>>(&mut self, channels: &[C]) {
        let frames = channels.iter().map(|channel| channel.as_ref().len()).min().unwrap_or(0);
        let mut frame = 0;
        while frame < frames {
            let take = (Peaks::SAMPLES_PER_BUCKET - self.filled).min(frames - frame);
            for channel in channels {
                for &sample in &channel.as_ref()[frame..frame + take] {
                    if sample < self.low {
                        self.low = sample;
                    }
                    if sample > self.high {
                        self.high = sample;
                    }
                }
            }
            self.filled += take;
            frame += take;
            if self.filled == Peaks::SAMPLES_PER_BUCKET {
                self.close();
            }
        }
    }

    fn close(&mut self) {
        self.mins.push(self.low);
        self.maxs.push(self.high);
        self.low = f32::INFINITY;
        self.high = f32::NEG_INFINITY;
        self.filled = 0;
    }

    /// The peaks, with the last partial slice included.
    pub fn finish(mut self) -> Peaks {
        if self.filled > 0 {
            self.close();
        }
        Peaks::new(self.sample_rate, self.mins, self.maxs)
    }
}
