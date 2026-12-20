//! The recent history of the signals of one port.
//!
//! A level says what a line is doing now, which is not what somebody watching a
//! line came to find out. A board pulled `DTR` and went quiet, `CTS` fell for
//! half a second and the data stopped with it, a device raised `DCD` and dropped
//! it again — all of that happens between two glances at a row of letters, and
//! the row looks the same afterwards as it did before. What is kept here is the
//! order those things happened in.
//!
//! One sample is one poll of the lines, taken whether the levels moved or not:
//! the picture drawn from it is a track over time, and a track carrying a sample
//! only where something changed has no time on its axis at all.
//!
//! A sample is one bit per signal — the five this side drives and the five the
//! peer does, counting each direction of the data as one — and the two queues of
//! the driver beside them. Six bytes, so a history of thousands of them is a few
//! tens of kibibytes.
//!
//! The queues are kept as the counts they are and not as a share of anything. How
//! full is full is not known until it has been seen full, and the fullest each of
//! them has been is [`LineScale`], which grows as the session runs: a caller
//! drawing a share works it out against the scale of the moment, so a scale that
//! grew does not leave the samples before it drawn too tall.
//!
//! Nothing here knows what a track looks like. Which order the rows stand in,
//! what they are painted in and how wide a bar is are questions about a window,
//! and the answer to all of them is somewhere else.

use super::lines::{ControlLines, LineEdges};
use std::collections::VecDeque;

/// How many polls of the lines the history keeps.
///
/// Two bytes each, so the whole of it is sixteen kibibytes. A window draws one
/// sample to a pixel, so the depth has to clear the widest screen there is and
/// not the widest window somebody happens to have open: this is more than twice
/// the pixels across a four thousand pixel display, which is what keeps the
/// number from being one that has to be set against a screen at all.
pub const LINE_HISTORY_SAMPLES: usize = 8192;

/// One signal a sample carries, which is one bit of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Bytes went to the device.
    Sent,
    /// The break condition, held from this side.
    Break,
    /// The port is not being read from this side.
    Held,
    /// Request To Send.
    Rts,
    /// Data Terminal Ready.
    Dtr,
    /// Bytes came from the device.
    Received,
    /// Clear To Send.
    Cts,
    /// Data Set Ready.
    Dsr,
    /// Data Carrier Detect.
    Carrier,
    /// Ring Indicator.
    ///
    /// It is a pulse and not a level: a modem raises it in time with the ringing
    /// of the line, and a device that has no telephone in it uses the one input
    /// nothing else needs for whatever it likes. [`LineSample::with_pulses`] is
    /// what keeps a pulse shorter than the step between two polls from falling
    /// between them.
    Ring,
}

impl Signal {
    /// Every signal a sample carries, which is every bit of it.
    pub const ALL: [Self; 10] = [
        Self::Sent,
        Self::Break,
        Self::Held,
        Self::Rts,
        Self::Dtr,
        Self::Received,
        Self::Cts,
        Self::Dsr,
        Self::Carrier,
        Self::Ring,
    ];

    /// Whether this side drives the signal rather than the peer.
    ///
    /// It is a fact about the line and not about a window, so it is answered
    /// here: `RTS` is driven from this end on every machine there is, and a
    /// caller that had to know which of them are would be a caller keeping a
    /// second copy of the wiring.
    pub fn outgoing(self) -> bool {
        matches!(
            self,
            Self::Sent | Self::Break | Self::Held | Self::Rts | Self::Dtr
        )
    }

    /// Which bit of a sample stands for it.
    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// The signals of one poll of the lines, and what the driver held at the time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LineSample {
    /// One bit per [`Signal`].
    signals: u16,
    /// Bytes the driver had taken off the line and nobody had read.
    input: u16,
    /// Bytes the driver had taken from this side and not put on the line.
    output: u16,
}

impl LineSample {
    /// The sample of one poll: the lines as the driver reported them, what this
    /// side is holding — the break condition and the reading — and whether a
    /// byte crossed in either direction since the poll before it.
    ///
    /// The two lines this side drives are taken as [`ControlLines::rts_up`] and
    /// [`ControlLines::dtr_up`] answer them, so a platform that cannot read them
    /// back draws what was asked for rather than a line that is never up.
    pub fn new(
        lines: &ControlLines,
        held_break: bool,
        held: bool,
        sent: bool,
        received: bool,
    ) -> Self {
        Self::default()
            .with(Signal::Sent, sent)
            .with(Signal::Break, held_break)
            .with(Signal::Held, held)
            .with(Signal::Rts, lines.rts_up())
            .with(Signal::Dtr, lines.dtr_up())
            .with(Signal::Received, received)
            .with(Signal::Cts, lines.cts)
            .with(Signal::Dsr, lines.dsr)
            .with(Signal::Carrier, lines.cd)
            .with(Signal::Ring, lines.ri)
    }

    /// The same sample with the lines that moved inside the step standing.
    ///
    /// A bar covers the step between two polls, so what it honestly says is that
    /// the signal stood *at some point inside it* — and a level read at one end
    /// of a step cannot say that. The counters of the driver can: a line whose
    /// count moved went up and came back, or came back and went up, and either
    /// way it stood.
    ///
    /// Only the four the peer drives are counted, so a line this side drives that
    /// moved and came back inside one step still leaves nothing to see. Polling
    /// faster is the only answer to that one.
    pub fn with_pulses(self, before: LineEdges, now: LineEdges) -> Self {
        let moved = now.moved(before);
        self.with(Signal::Cts, self.has(Signal::Cts) || moved.cts != 0)
            .with(Signal::Dsr, self.has(Signal::Dsr) || moved.dsr != 0)
            .with(
                Signal::Carrier,
                self.has(Signal::Carrier) || moved.carrier != 0,
            )
            .with(Signal::Ring, self.has(Signal::Ring) || moved.ring != 0)
    }

    /// The same sample carrying what the two queues of the driver held.
    ///
    /// Saturated rather than wrapped: a queue larger than a word is a queue no
    /// driver of a serial port keeps, and a number that wrapped would be drawn as
    /// a queue that emptied.
    pub fn with_queues(self, input: usize, output: usize) -> Self {
        Self {
            input: input.min(u16::MAX as usize) as u16,
            output: output.min(u16::MAX as usize) as u16,
            ..self
        }
    }

    /// Whether the given signal stood in this sample.
    pub fn has(self, signal: Signal) -> bool {
        self.signals & signal.bit() != 0
    }

    /// Bytes the driver had taken off the line and nobody had read.
    pub fn input_queue(self) -> u16 {
        self.input
    }

    /// Bytes the driver had taken from this side and not put on the line.
    pub fn output_queue(self) -> u16 {
        self.output
    }

    /// The same sample with one signal standing or not.
    fn with(self, signal: Signal, standing: bool) -> Self {
        let signals = match standing {
            true => self.signals | signal.bit(),
            false => self.signals & !signal.bit(),
        };
        Self { signals, ..self }
    }
}

/// The fullest each queue of the driver has been seen.
///
/// It is what a share is worked out against, and it only grows: how full is full
/// is not known until it has been seen full, and a scale that fell back would
/// draw the same queue taller than it drew it a moment ago. It converges on the
/// capacity of the buffer, which is the one number no call of the driver answers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LineScale {
    /// The fullest the input queue has been.
    pub input: u16,
    /// The fullest the output queue has been.
    pub output: u16,
}

/// The newest [`LINE_HISTORY_SAMPLES`] samples, oldest first.
#[derive(Debug)]
pub struct LineHistory {
    samples: VecDeque<LineSample>,
    scale: LineScale,
}

impl Default for LineHistory {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(LINE_HISTORY_SAMPLES),
            scale: LineScale::default(),
        }
    }
}

impl LineHistory {
    /// A history that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a sample, dropping the oldest one when the history is full.
    ///
    /// The scale of the queues grows with it and never with the dropping: a
    /// sample that fell off the end still happened, and a scale that forgot it
    /// would redraw everything left taller for it.
    pub fn push(&mut self, sample: LineSample) {
        if self.samples.len() >= LINE_HISTORY_SAMPLES {
            self.samples.pop_front();
        }
        self.scale.input = self.scale.input.max(sample.input_queue());
        self.scale.output = self.scale.output.max(sample.output_queue());
        self.samples.push_back(sample);
    }

    /// The fullest each queue has been seen.
    pub fn scale(&self) -> LineScale {
        self.scale
    }

    /// Copies at most `count` of the newest samples into `out`, oldest first.
    ///
    /// `out` is cleared and never grown past what it already stands at, so a
    /// caller handing the same buffer over every frame allocates once and never
    /// again.
    pub fn newest_into(&self, count: usize, out: &mut Vec<LineSample>) {
        out.clear();
        let older = self.samples.len().saturating_sub(count);
        out.extend(self.samples.iter().skip(older).copied());
    }

    /// Throws everything away, which is what a connection that is not the one
    /// before it begins with.
    pub fn clear(&mut self) {
        self.samples.clear();
        self.scale = LineScale::default();
    }

    /// How many samples it holds.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every signal reads back out of the byte it went into, and none of them
    /// answers for its neighbour.
    ///
    /// One signal per bit is one slip away from a window drawing the carrier
    /// where the break was, so each of them is set on its own and all the others
    /// are asked whether they moved.
    #[test]
    fn every_signal_of_a_sample_answers_only_for_itself() {
        for signal in Signal::ALL {
            let sample = LineSample::default().with(signal, true);

            assert!(sample.has(signal), "{signal:?}");
            for other in Signal::ALL.iter().filter(|other| **other != signal) {
                assert!(!sample.has(*other), "{signal:?} answered for {other:?}");
            }
        }
    }

    /// A sample is built from what the driver said, and the two lines this side
    /// drives are taken as they are reported rather than as they were asked
    /// for.
    #[test]
    fn a_sample_carries_what_the_driver_reported() {
        let lines = ControlLines {
            rts_asked: true,
            rts: Some(false),
            dtr_asked: false,
            dtr: Some(true),
            cts: true,
            dsr: false,
            cd: true,
            ri: true,
        };

        let sample = LineSample::new(&lines, true, false, false, true);

        assert!(!sample.has(Signal::Rts), "the line is what it is");
        assert!(sample.has(Signal::Dtr));
        assert!(sample.has(Signal::Cts));
        assert!(!sample.has(Signal::Dsr));
        assert!(sample.has(Signal::Carrier));
        assert!(sample.has(Signal::Ring));
        assert!(sample.has(Signal::Break));
        assert!(!sample.has(Signal::Sent));
        assert!(sample.has(Signal::Received));
    }

    /// A line the platform cannot read back falls to what was asked for, so a
    /// window on Windows draws the level this side drove rather than a line
    /// that is never up.
    #[test]
    fn a_line_the_driver_does_not_report_is_what_was_asked_for() {
        let lines = ControlLines {
            rts_asked: true,
            dtr_asked: false,
            rts: None,
            dtr: None,
            ..ControlLines::default()
        };

        let sample = LineSample::new(&lines, false, false, false, false);

        assert!(sample.has(Signal::Rts));
        assert!(!sample.has(Signal::Dtr));
    }

    /// The signals this side drives are told from the ones the peer drives,
    /// which is what the two groups of a window are built from.
    #[test]
    fn the_signals_this_side_drives_are_named() {
        let outgoing: Vec<Signal> = Signal::ALL
            .into_iter()
            .filter(|signal| signal.outgoing())
            .collect();

        assert_eq!(
            outgoing,
            vec![
                Signal::Sent,
                Signal::Break,
                Signal::Held,
                Signal::Rts,
                Signal::Dtr
            ]
        );
    }

    /// A pulse that came and went between two polls is drawn, because the
    /// counters of the driver saw it even though the level did not.
    ///
    /// This is the whole reason the counters are read. A ring lasts seconds and a
    /// level would catch it, but a device using that input as a trigger raises it
    /// for microseconds, and the bar of the step it happened in has to be filled
    /// or the picture says the line was quiet when it was not.
    #[test]
    fn a_pulse_that_came_and_went_between_two_polls_still_stands() {
        let quiet = ControlLines::default();
        let before = LineEdges {
            ring: 6,
            ..LineEdges::default()
        };
        let after = LineEdges {
            ring: 8,
            ..LineEdges::default()
        };

        let level_only = LineSample::new(&quiet, false, false, false, false);
        assert!(!level_only.has(Signal::Ring), "the level says nothing");

        let with_counters = level_only.with_pulses(before, after);
        assert!(
            with_counters.has(Signal::Ring),
            "the counters say it happened"
        );
        assert!(
            !with_counters.has(Signal::Cts),
            "and only of the line that moved"
        );
        assert!(!with_counters.has(Signal::Dsr));
        assert!(!with_counters.has(Signal::Carrier));
    }

    /// A line that stood at the poll stands whatever the counters did, and
    /// counters that did not move take nothing down.
    #[test]
    fn counters_that_did_not_move_leave_a_standing_line_alone() {
        let carrying = ControlLines {
            cts: true,
            ..ControlLines::default()
        };
        let edges = LineEdges {
            cts: 3,
            ..LineEdges::default()
        };

        let sample =
            LineSample::new(&carrying, false, false, false, false).with_pulses(edges, edges);

        assert!(sample.has(Signal::Cts));
    }

    /// Only the four the peer drives are counted, so the two this side drives are
    /// what the level said and nothing more.
    #[test]
    fn the_lines_this_side_drives_are_not_counted() {
        let moved = LineEdges {
            cts: 1,
            dsr: 1,
            carrier: 1,
            ring: 1,
        };

        let sample = LineSample::new(&ControlLines::default(), false, false, false, false)
            .with_pulses(LineEdges::default(), moved);

        assert!(!sample.has(Signal::Rts));
        assert!(!sample.has(Signal::Dtr));
    }

    /// The history keeps the newest and drops the oldest, in that order.
    ///
    /// A window reading it the other way round would draw the past on the right
    /// and call it now.
    #[test]
    fn the_oldest_sample_is_the_one_that_goes_when_the_history_is_full() {
        let older = LineSample::default().with(Signal::Sent, true);
        let newer = LineSample::default();
        let pushed_out = 3;

        let mut history = LineHistory::new();
        for _ in 0..LINE_HISTORY_SAMPLES {
            history.push(older);
        }
        for _ in 0..pushed_out {
            history.push(newer);
        }

        assert_eq!(history.len(), LINE_HISTORY_SAMPLES, "it holds no more");

        let mut out = Vec::new();
        history.newest_into(LINE_HISTORY_SAMPLES, &mut out);

        assert_eq!(
            out.iter().filter(|sample| sample.has(Signal::Sent)).count(),
            LINE_HISTORY_SAMPLES - pushed_out,
            "the oldest three went and no others"
        );
        assert!(
            out[out.len() - pushed_out..]
                .iter()
                .all(|sample| !sample.has(Signal::Sent)),
            "and the newest stand last"
        );
        assert!(
            out[0].has(Signal::Sent),
            "the oldest that is left stands first"
        );
    }

    /// A copy into a buffer that already held something carries nothing of it,
    /// and asks for no more than it was told to: the window hands the same
    /// buffer over in every frame.
    #[test]
    fn a_copy_of_the_newest_samples_leaves_nothing_of_what_stood_there() {
        let mut history = LineHistory::new();
        for signal in [Signal::Rts, Signal::Cts, Signal::Dsr] {
            history.push(LineSample::default().with(signal, true));
        }

        let mut out = vec![LineSample::default().with(Signal::Break, true); 9];
        history.newest_into(2, &mut out);

        assert_eq!(out.len(), 2, "no more than was asked for");
        assert!(out[0].has(Signal::Cts), "and they are the newest two");
        assert!(out[1].has(Signal::Dsr));
        assert!(
            !out.iter().any(|sample| sample.has(Signal::Break)),
            "nothing of what stood in the buffer is left"
        );

        history.newest_into(99, &mut out);
        assert_eq!(
            out.len(),
            3,
            "asking for more than there is answers all of it"
        );

        history.clear();
        history.newest_into(99, &mut out);
        assert!(out.is_empty());
        assert!(history.is_empty());
    }
}
