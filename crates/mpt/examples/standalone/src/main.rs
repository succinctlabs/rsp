use evm2::block::bundle_state::BundleState;
use rsp_mpt::{EthereumState, StateTries};

fn main() {
    let mut state =
        EthereumState { state_trie: Default::default(), storage_tries: Default::default() };
    let parent_root = state.state_root();
    state.update_from_bundle(&BundleState::default());
    assert_eq!(state.state_root(), parent_root);
}
