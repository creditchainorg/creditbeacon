use beacon_chain::test_utils::{BeaconChainHarness, test_spec};
use fork_choice::{Error, ForkChoiceStore, InvalidBlock, PayloadVerificationStatus};
use std::time::Duration;
use types::MinimalEthSpec;

// Keep this regression enabled in debug builds. The old assertion aborted a range-sync
// import if the lookahead timer ran between reading the clock and acquiring the lock.
#[tokio::test]
async fn import_after_fork_choice_lookahead() {
    let harness = BeaconChainHarness::builder(MinimalEthSpec)
        .spec(test_spec::<MinimalEthSpec>().into())
        .deterministic_keypairs(64)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .build();
    harness.advance_slot();
    let observed = harness.get_current_slot();
    let ((block, _), state) = harness
        .make_block(harness.get_current_state(), observed)
        .await;
    let spec = &harness.chain.spec;
    let mut choice = harness.chain.canonical_head.fork_choice_write_lock();
    let ahead = observed.saturating_add(1_u64);
    choice.get_head(ahead, spec).unwrap();
    let boost = choice.fc_store().proposer_boost_root();

    choice
        .on_block(
            observed,
            block.message(),
            block.canonical_root(),
            Duration::ZERO,
            &state,
            PayloadVerificationStatus::Verified,
            spec,
        )
        .unwrap();
    assert!(choice.contains_block(&block.canonical_root()));
    assert_eq!(choice.fc_store().get_current_slot(), ahead);
    assert_eq!(choice.fc_store().proposer_boost_root(), boost);

    // Advancing fork choice still leaves later blocks ineligible.
    let mut future = (*block).clone();
    *future.message_mut().slot_mut() = ahead.saturating_add(1_u64);
    let rejected = choice.on_block(
        observed,
        future.message(),
        future.canonical_root(),
        Duration::ZERO,
        &state,
        PayloadVerificationStatus::Verified,
        spec,
    );
    assert!(matches!(
        rejected,
        Err(Error::InvalidBlock(InvalidBlock::FutureSlot { current_slot, .. }))
            if current_slot == ahead
    ));
    assert!(!choice.contains_block(&future.canonical_root()));
}
