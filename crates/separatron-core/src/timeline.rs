/// The part of the song the waveforms show: zoom 1 shows it all, zoom 4 a quarter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineWindow {
    zoom: f64,
    /// First second shown.
    start: f64,
}

impl Default for TimelineWindow {
    fn default() -> Self {
        Self { zoom: 1.0, start: 0.0 }
    }
}

impl TimelineWindow {
    pub const MAX_ZOOM: f64 = 100.0;

    pub fn new(zoom: f64, start: f64) -> Self {
        Self { zoom, start }
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    pub fn start(&self) -> f64 {
        self.start
    }

    pub fn length(&self, duration: f64) -> f64 {
        duration / self.zoom
    }

    /// Seconds under a point at `fraction` (0...1) of the lane width.
    pub fn time_at_fraction(&self, fraction: f64, duration: f64) -> f64 {
        self.start + fraction * self.length(duration)
    }

    /// Where a time falls across the lane, 0...1 when visible.
    pub fn fraction_of(&self, time: f64, duration: f64) -> f64 {
        let visible = self.length(duration);
        if visible > 0.0 { (time - self.start) / visible } else { 0.0 }
    }

    /// Zooms by `factor`, keeping `anchor` (seconds) at the same place on screen.
    pub fn zoom_by(&mut self, factor: f64, anchor: f64, duration: f64) {
        if !(duration > 0.0 && factor > 0.0) {
            return;
        }
        let place = self.fraction_of(anchor, duration);
        self.zoom = (self.zoom * factor).clamp(1.0, Self::MAX_ZOOM);
        self.start = anchor - place * self.length(duration);
        self.clamp(duration);
    }

    pub fn pan(&mut self, seconds: f64, duration: f64) {
        self.start += seconds;
        self.clamp(duration);
    }

    /// Turns the page when the playhead leaves the view.
    pub fn follow(&mut self, position: f64, duration: f64) {
        let visible = self.length(duration);
        if !(position < self.start || position > self.start + visible) {
            return;
        }
        self.start = position - visible * 0.05;
        self.clamp(duration);
    }

    pub fn show_all(&mut self) {
        self.zoom = 1.0;
        self.start = 0.0;
    }

    pub fn clamp(&mut self, duration: f64) {
        self.zoom = self.zoom.clamp(1.0, Self::MAX_ZOOM);
        self.start = self.start.min((duration - self.length(duration)).max(0.0)).max(0.0);
    }
}
