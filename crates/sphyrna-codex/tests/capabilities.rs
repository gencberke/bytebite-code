use sphyrna_codex::CodexProvider;
use sphyrna_provider::Provider;
use sphyrna_provider_test_support::ProcessProvider;
use std::path::PathBuf;

#[test]
fn adapter_descriptors_only_advertise_currently_implemented_operations() {
    let codex = CodexProvider::new(PathBuf::from("/not-started/codex"));
    let available = codex.descriptor().capabilities;
    assert!(available.continuation && available.interrupt && available.approvals);
    assert!(
        !available.steering
            && !available.questions
            && !available.rollback
            && !available.fork
            && !available.attachments
    );
    let fake = ProcessProvider::new(PathBuf::from("/not-started/fake"));
    let available = fake.descriptor().capabilities;
    assert!(available.interrupt);
    assert!(
        !available.continuation
            && !available.approvals
            && !available.steering
            && !available.questions
            && !available.rollback
            && !available.fork
            && !available.attachments
    );
}
