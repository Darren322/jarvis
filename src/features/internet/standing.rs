//! What the checks so far prove. Pure.

use crate::clients::internet::Reach;

/// Whether there is internet, as far as the checks prove it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Connectivity {
    /// No check has ended yet. No caller may treat this as offline.
    Unknown,
    Online,
    /// There is a network, but the internet did not answer.
    NoInternet,
    /// There is no way to send at all.
    NoNetwork,
}

/// [`Connectivity`], and whether one more failed check would end "online".
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Standing {
    Unknown,
    Online,
    /// Still online: one failed check is no proof.
    OnlineFailedOnce,
    NoInternet,
    NoNetwork,
}

impl Standing {
    pub(super) fn after(self, reached: Reach) -> Self {
        match (self, reached) {
            (_, Reach::Answered) => Self::Online,
            (Self::Online, Reach::Unanswered | Reach::Unreachable) => Self::OnlineFailedOnce,
            (
                Self::Unknown | Self::OnlineFailedOnce | Self::NoInternet | Self::NoNetwork,
                Reach::Unanswered,
            ) => Self::NoInternet,
            (
                Self::Unknown | Self::OnlineFailedOnce | Self::NoInternet | Self::NoNetwork,
                Reach::Unreachable,
            ) => Self::NoNetwork,
        }
    }

    pub(super) fn internet(self) -> Connectivity {
        match self {
            Self::Unknown => Connectivity::Unknown,
            Self::Online | Self::OnlineFailedOnce => Connectivity::Online,
            Self::NoInternet => Connectivity::NoInternet,
            Self::NoNetwork => Connectivity::NoNetwork,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/internet/standing_tests.rs"]
mod tests;
