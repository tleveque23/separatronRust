//! A small linear resampler for stereo frames, for the rare file or output device that doesn't run at the
//! rate of the mix.

/// Streams stereo frames from one rate to another, a block at a time.
#[derive(Debug, Clone)]
pub struct Linear {
    /// Input frames per output frame.
    step: f64,
    /// Where the next output frame is, counted from `last` (0) into the next input block (1, 2, …).
    position: f64,
    /// The last input frame of the previous block.
    last: [f32; 2],
}

impl Linear {
    pub fn new(input_rate: u32, output_rate: u32) -> Self {
        Self { step: f64::from(input_rate) / f64::from(output_rate), position: 1.0, last: [0.0; 2] }
    }

    /// Input frames per output frame.
    pub fn step(&self) -> f64 {
        self.step
    }

    /// Forgets the previous blocks (after a seek).
    pub fn reset(&mut self) {
        self.position = 1.0;
        self.last = [0.0; 2];
    }

    /// Appends to `output` every frame that `input` (interleaved stereo) completes.
    pub fn process(&mut self, input: &[f32], output: &mut Vec<f32>) {
        let frames = input.len() / 2;
        if frames == 0 {
            return;
        }
        let frame = |index: usize| -> [f32; 2] {
            if index == 0 { self.last } else { [input[2 * (index - 1)], input[2 * (index - 1) + 1]] }
        };
        while self.position < frames as f64 {
            let index = self.position as usize;
            let fraction = (self.position - index as f64) as f32;
            let (a, b) = (frame(index), frame(index + 1));
            output.push(a[0] + (b[0] - a[0]) * fraction);
            output.push(a[1] + (b[1] - a[1]) * fraction);
            self.position += self.step;
        }
        self.position -= frames as f64;
        self.last = [input[2 * (frames - 1)], input[2 * (frames - 1) + 1]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_keeps_every_frame() {
        let mut linear = Linear::new(44_100, 44_100);
        let input: Vec<f32> = (0..20).map(|i| i as f32).collect();
        let mut output = Vec::new();
        linear.process(&input[..8], &mut output);
        linear.process(&input[8..], &mut output);
        // One frame stays behind, waiting for the next block.
        assert_eq!(output, input[..18]);
    }

    #[test]
    fn doubling_the_rate_doubles_the_frames() {
        let mut linear = Linear::new(22_050, 44_100);
        let input: Vec<f32> = (0..200).flat_map(|i| [i as f32, -(i as f32)]).collect();
        let mut output = Vec::new();
        for block in input.chunks(14) {
            linear.process(block, &mut output);
        }
        assert_eq!(output.len() / 2, 398);
        // Halfway between two frames.
        assert_eq!(&output[2..4], &[0.5, -0.5]);
        assert_eq!(&output[4..6], &[1.0, -1.0]);
    }
}
