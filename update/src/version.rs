//! Version numbers and channels: `0.12.0-beta.3` is the third beta of 0.12.0.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// From the least to the most stable, which is also their order for a same number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    Alpha,
    Beta,
    Stable,
}

impl Channel {
    /// The channel of a build, read from its own number.
    pub fn of(version: &str) -> Self {
        Version::parse(version).map_or(Self::Stable, |version| version.channel)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Alpha => "alpha",
            Self::Beta => "beta",
            Self::Stable => "stable",
        }
    }

    /// A channel also gets the versions of the more stable ones: nobody stays on an old beta.
    pub fn accepts(self, version: Version) -> bool {
        version.channel >= self
    }
}

/// The name saved in the settings; an unknown one is left to the caller, which then keeps the default.
impl FromStr for Channel {
    type Err = ();

    fn from_str(name: &str) -> Result<Self, ()> {
        [Self::Alpha, Self::Beta, Self::Stable].into_iter().find(|channel| channel.name() == name).ok_or(())
    }
}

/// The derived order is the one of Semantic Versioning: the fields must stay in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    numbers: [u64; 3],
    channel: Channel,
    count: u64,
}

impl Version {
    /// `None` for anything but `1.2.3`, `1.2.3-beta.4` and `1.2.3-alpha.4`.
    pub fn parse(text: &str) -> Option<Self> {
        let (numbers, suffix) = text.split_once('-').map_or((text, None), |(numbers, suffix)| (numbers, Some(suffix)));
        let numbers: Vec<u64> = numbers.split('.').map(|number| number.parse().ok()).collect::<Option<_>>()?;
        let (channel, count) = match suffix.map(|suffix| suffix.split_once('.')) {
            None => (Channel::Stable, 0),
            Some(Some(("beta", count))) => (Channel::Beta, count.parse().ok()?),
            Some(Some(("alpha", count))) => (Channel::Alpha, count.parse().ok()?),
            Some(_) => return None,
        };
        Some(Self { numbers: numbers.try_into().ok()?, channel, count })
    }

    pub fn channel(self) -> Channel {
        self.channel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_follow_the_semantic_versioning_order() {
        let sorted = [
            "0.9.3",
            "0.10.0",
            "0.11.0-alpha.1",
            "0.11.0-alpha.12",
            "0.11.0-beta.1",
            "0.11.0-beta.2",
            "0.11.0-beta.10",
            "0.11.0",
            "0.11.1-beta.1",
            "0.12.0-alpha.1",
            "1.0.0",
        ];
        let versions: Vec<Version> = sorted.iter().map(|text| Version::parse(text).unwrap()).collect();
        assert!(versions.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn other_forms_are_not_versions() {
        for text in ["", "0.11", "0.11.0.1", "v0.11.0", "0.11.0-beta", "0.11.0-beta.x", "0.11.0-rc.1", "nightly"] {
            assert_eq!(Version::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn channels_are_nested() {
        let accepts = |channel: Channel, text| channel.accepts(Version::parse(text).unwrap());
        assert!(accepts(Channel::Stable, "0.11.0"));
        assert!(!accepts(Channel::Stable, "0.11.0-beta.1"));
        assert!(accepts(Channel::Beta, "0.11.0") && accepts(Channel::Beta, "0.11.0-beta.1"));
        assert!(!accepts(Channel::Beta, "0.11.0-alpha.1"));
        assert!(["0.11.0", "0.11.0-beta.1", "0.11.0-alpha.1"].iter().all(|text| accepts(Channel::Alpha, text)));
        assert_eq!(Channel::of("0.12.0-beta.3"), Channel::Beta);
        assert_eq!(Channel::of("0.11.0"), Channel::Stable);
    }

    #[test]
    fn channels_are_saved_by_name() {
        for channel in [Channel::Alpha, Channel::Beta, Channel::Stable] {
            assert_eq!(channel.name().parse(), Ok(channel));
            assert_eq!(serde_json::to_value(channel).unwrap(), channel.name());
        }
        assert_eq!("nightly".parse::<Channel>(), Err(()));
    }
}
