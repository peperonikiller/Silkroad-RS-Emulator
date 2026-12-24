use crate::config::PatchConfig;
use silkroad_gateway_protocol::PatchFile;
use tracing::warn;

pub(crate) enum PatchInformation {
    UpToDate,
    /// Not produced yet: the gateway cannot list the files of an update.
    #[allow(dead_code)]
    RequiresUpdate {
        files: Vec<PatchFile>,
        target_version: u32,
        host: String,
    },
    Outdated,
}

pub(crate) enum Patcher {
    AcceptAll,
    AcceptMatching {
        min: u32,
        current: u32,
        #[allow(dead_code)]
        dir: String,
        #[allow(dead_code)]
        remote: String,
    },
}

impl Patcher {
    pub(crate) fn new(config: PatchConfig) -> Self {
        Patcher::AcceptMatching {
            min: config.minimum_client_version,
            current: config.expected_client_version,
            dir: config.dir,
            remote: config.remote_url,
        }
    }

    pub(crate) fn allow_all() -> Self {
        Patcher::AcceptAll
    }

    pub fn get_patch_information(&self, version: u32) -> PatchInformation {
        match &self {
            Patcher::AcceptAll => PatchInformation::UpToDate,
            Patcher::AcceptMatching { min, current, .. } => {
                if version == *current {
                    PatchInformation::UpToDate
                } else if version < *current && version >= *min {
                    // An update reply without files could never finish. Refuse the
                    // version with the reply that unsupported clients already get.
                    warn!(
                        version,
                        current, "Client needs an update, but serving patches is not implemented"
                    );
                    PatchInformation::Outdated
                } else {
                    PatchInformation::Outdated
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outdated_clients_get_an_answer_instead_of_a_panic() {
        let patcher = Patcher::new(PatchConfig {
            remote_url: "http://localhost".into(),
            dir: "patches".into(),
            expected_client_version: 696,
            minimum_client_version: 690,
        });
        assert!(matches!(patcher.get_patch_information(696), PatchInformation::UpToDate));
        for version in [689, 690, 695, 697] {
            assert!(matches!(patcher.get_patch_information(version), PatchInformation::Outdated));
        }
    }
}
