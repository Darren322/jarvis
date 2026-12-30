use std::io;

use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt},
    sync::mpsc,
};

use crate::features::control::{Notice, Tap};

const MAX_INPUT_BYTES: usize = 2_048;
const MAX_FRAMED_INPUT_BYTES: usize = MAX_INPUT_BYTES + 2;

pub(crate) enum InputLine {
    Eof,
    Prompt(String),
    Rejected(InputRejection),
}

impl InputLine {
    /// Applies the typed-input rules (length cap, not blank) to text that was not typed,
    /// such as a transcript, so it is accepted or rejected exactly like a typed line.
    pub(crate) fn from_text(text: String) -> Self {
        if text.len() > MAX_INPUT_BYTES {
            Self::Rejected(InputRejection::TooLong)
        } else if text.trim().is_empty() {
            Self::Rejected(InputRejection::Blank)
        } else {
            Self::Prompt(text)
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum InputRejection {
    TooLong,
    InvalidUtf8,
    Blank,
}

impl InputRejection {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::TooLong => "the line exceeds the 2,048-byte limit.",
            Self::InvalidUtf8 => "the line is not valid UTF-8.",
            Self::Blank => "blank messages are not sent to the assistant.",
        }
    }
}

/// Taps from a touch front end, read beside the typed line. This is the REPL's one
/// seam for a second input source: whoever owns the screen (the orb interface)
/// holds the sending half, and the terminal code never learns who that is.
///
/// A tap is handled when the loop reaches a point that reads taps, with the state
/// the loop is in at that moment.
pub(crate) struct Taps(Option<mpsc::Receiver<Tap>>);

impl Taps {
    /// No touch front end: `next` never completes.
    pub(crate) fn none() -> Self {
        Self(None)
    }

    pub(crate) fn new(taps: mpsc::Receiver<Tap>) -> Self {
        Self(Some(taps))
    }

    /// The next tap. Never completes without a source or once the source is gone.
    /// Safe to drop at any `.await`: a tap is only taken when this returns.
    pub(crate) async fn next(&mut self) -> Tap {
        if let Some(taps) = self.0.as_mut() {
            if let Some(tap) = taps.recv().await {
                return tap;
            }
            self.0 = None;
        }
        std::future::pending().await
    }
}

/// Lines background features have for Darren, read only while the loop is idle:
/// one that arrives during an answer or a recording waits in its bounded queue
/// until the loop is idle again.
pub(crate) struct Announcements {
    /// What Jarvis tells by himself (the camera failing, C6 of jarvis-ui ticket
    /// 11).
    by_himself: Option<mpsc::Receiver<Notice>>,
    /// What answers something Darren did on the screen.
    answers: Option<mpsc::Receiver<Notice>>,
}

/// One line from a background feature, by whether Darren asked for it.
pub(crate) enum Announced {
    /// Nobody asked: it is kept for the Alerts page (speaks-first 07).
    ByHimself(Notice),
    Answer(Notice),
}

impl Announcements {
    /// With what Jarvis tells by himself.
    pub(crate) fn new(by_himself: mpsc::Receiver<Notice>) -> Self {
        Self {
            by_himself: Some(by_himself),
            answers: None,
        }
    }

    /// As well as the lines that answer a tap.
    pub(crate) fn and_answers(mut self, answers: mpsc::Receiver<Notice>) -> Self {
        self.answers = Some(answers);
        self
    }

    /// The next line. Never completes once every sender is gone.
    /// Safe to drop at any `.await`: a line is only taken when this returns.
    pub(crate) async fn next(&mut self) -> Announced {
        tokio::select! {
            notice = next_line(&mut self.by_himself) => Announced::ByHimself(notice),
            notice = next_line(&mut self.answers) => Announced::Answer(notice),
        }
    }
}

/// The next line of `lines`, or never once there is none to come.
async fn next_line(lines: &mut Option<mpsc::Receiver<Notice>>) -> Notice {
    if let Some(receiver) = lines.as_mut() {
        if let Some(notice) = receiver.recv().await {
            return notice;
        }
        *lines = None;
    }
    std::future::pending().await
}

pub(crate) struct InputReader<R> {
    reader: R,
    partial: Vec<u8>,
    discarding_overflow: bool,
}

impl<R> InputReader<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self {
            reader,
            partial: Vec::with_capacity(MAX_FRAMED_INPUT_BYTES),
            discarding_overflow: false,
        }
    }
}

pub(crate) async fn read_input_line<R>(reader: &mut InputReader<R>) -> io::Result<InputLine>
where
    R: AsyncBufRead + Unpin,
{
    // LEARNING: `R` may be any reader with these capabilities, like a Java
    // generic method bounded by interfaces. `Unpin` means its address need not
    // stay fixed while async helpers poll it; Tokio requires this bound here.
    loop {
        let (consumed, terminated, copied, eof) = {
            let available = reader.reader.fill_buf().await?;
            if available.is_empty() {
                (0, false, Vec::new(), true)
            } else {
                let newline = available.iter().position(|byte| *byte == b'\n');
                let consumed = newline.map_or(available.len(), |index| index + 1);
                let remaining = MAX_FRAMED_INPUT_BYTES.saturating_sub(reader.partial.len());
                let copy_len = if reader.discarding_overflow {
                    0
                } else {
                    consumed.min(remaining.saturating_add(1))
                };
                (
                    consumed,
                    newline.is_some(),
                    available[..copy_len].to_vec(),
                    false,
                )
            }
        };

        if eof {
            if reader.discarding_overflow {
                reader.discarding_overflow = false;
                reader.partial.clear();
                return Ok(InputLine::Rejected(InputRejection::TooLong));
            }
            if reader.partial.is_empty() {
                return Ok(InputLine::Eof);
            }
            let bytes = std::mem::take(&mut reader.partial);
            return decode_input(bytes, false);
        }

        if !reader.discarding_overflow {
            if reader.partial.len().saturating_add(copied.len()) > MAX_FRAMED_INPUT_BYTES {
                reader.partial.clear();
                reader.discarding_overflow = true;
            } else {
                reader.partial.extend_from_slice(&copied);
                if !terminated && reader.partial.len() > MAX_INPUT_BYTES {
                    reader.partial.clear();
                    reader.discarding_overflow = true;
                }
            }
        }
        reader.reader.consume(consumed);

        if terminated {
            if reader.discarding_overflow {
                reader.discarding_overflow = false;
                reader.partial.clear();
                return Ok(InputLine::Rejected(InputRejection::TooLong));
            }
            let bytes = std::mem::take(&mut reader.partial);
            return decode_input(bytes, true);
        }
    }
}

fn decode_input(mut bytes: Vec<u8>, terminated: bool) -> io::Result<InputLine> {
    if terminated {
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Ok(InputLine::Rejected(InputRejection::TooLong));
    }
    let prompt = match String::from_utf8(bytes) {
        Ok(prompt) => prompt,
        Err(_) => return Ok(InputLine::Rejected(InputRejection::InvalidUtf8)),
    };
    Ok(InputLine::from_text(prompt))
}

#[cfg(test)]
#[path = "../../../tests/unit/interfaces/cli/input_tests.rs"]
mod tests;
