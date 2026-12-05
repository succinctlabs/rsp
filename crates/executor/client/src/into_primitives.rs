use std::sync::Arc;

use alloy_consensus::{Block, Header, TxEnvelope};
use alloy_network::{Ethereum, Network};
use reth_chainspec::ChainSpec;
use reth_consensus::HeaderValidator;
use reth_consensus_common::validation::{
    validate_block_pre_execution, validate_shanghai_withdrawals,
};
use reth_errors::ConsensusError;
use reth_ethereum_consensus::EthBeaconConsensus;
use reth_ethereum_primitives::EthPrimitives;
use reth_execution_types::BlockExecutionOutput;
use reth_primitives_traits::{NodePrimitives, RecoveredBlock, SealedHeader};

pub trait IntoPrimitives<N: Network>: NodePrimitives {
    fn into_primitive_block(block: N::BlockResponse) -> Self::Block;

    fn into_consensus_header(header: N::HeaderResponse) -> Header;
}

pub trait FromInput: NodePrimitives {
    fn from_input_block(block: Block<Self::SignedTx>) -> Self::Block;
}

pub trait IntoInput: NodePrimitives {
    fn into_input_block(block: Self::Block) -> Block<Self::SignedTx>;
}

pub trait BlockValidator<CS>: NodePrimitives {
    fn validate_header(header: &SealedHeader, chain_spec: Arc<CS>) -> Result<(), ConsensusError>;

    fn validate_block(
        block: &RecoveredBlock<Self::Block>,
        chain_spec: Arc<CS>,
    ) -> Result<(), ConsensusError>;

    fn validate_header_against_parent(
        header: &SealedHeader,
        parent: &SealedHeader,
        chain_spec: Arc<CS>,
    ) -> Result<(), ConsensusError>;

    fn validate_block_post_execution(
        block: &RecoveredBlock<Self::Block>,
        chain_spec: Arc<CS>,
        execution_output: &BlockExecutionOutput<Self::Receipt>,
        block_access_list_hash: Option<alloy_primitives::B256>,
    ) -> Result<(), ConsensusError>;
}

impl IntoPrimitives<Ethereum> for EthPrimitives {
    fn into_primitive_block(block: alloy_rpc_types::Block) -> Self::Block {
        let block = block.map_transactions(|tx| TxEnvelope::from(tx).into());
        block.into_consensus()
    }

    fn into_consensus_header(header: alloy_rpc_types::Header) -> Header {
        header.into()
    }
}

impl FromInput for EthPrimitives {
    fn from_input_block(block: Block<Self::SignedTx>) -> Self::Block {
        block
    }
}

impl IntoInput for EthPrimitives {
    fn into_input_block(block: Self::Block) -> Block<Self::SignedTx> {
        block
    }
}

impl BlockValidator<ChainSpec> for EthPrimitives {
    fn validate_header(
        header: &SealedHeader,
        chain_spec: Arc<ChainSpec>,
    ) -> Result<(), ConsensusError> {
        EthBeaconConsensus::new(chain_spec).validate_header(header)
    }

    fn validate_block(
        recovered: &RecoveredBlock<Self::Block>,
        chain_spec: Arc<ChainSpec>,
    ) -> Result<(), ConsensusError> {
        use reth_chainspec::EthereumHardforks;

        Self::validate_header(recovered.sealed_header(), chain_spec.clone())?;

        // Reth checks withdrawals only from Shanghai onward. Earlier bodies must also
        // match what their headers commit to.
        let header = recovered.header();
        if !chain_spec.is_shanghai_active_at_timestamp(header.timestamp) {
            match (&header.withdrawals_root, &recovered.body().withdrawals) {
                (None, None) => {}
                (Some(_), Some(_)) => validate_shanghai_withdrawals(recovered.sealed_block())?,
                _ => return Err(ConsensusError::WithdrawalsRootUnexpected),
            }
        }
        validate_block_pre_execution(recovered.sealed_block(), &chain_spec)
    }

    fn validate_header_against_parent(
        header: &SealedHeader,
        parent: &SealedHeader,
        chain_spec: Arc<ChainSpec>,
    ) -> Result<(), ConsensusError> {
        let validator = EthBeaconConsensus::new(chain_spec);

        validator.validate_header_against_parent(header, parent)
    }

    fn validate_block_post_execution(
        block: &RecoveredBlock<Self::Block>,
        chain_spec: Arc<ChainSpec>,
        execution_output: &BlockExecutionOutput<Self::Receipt>,
        block_access_list_hash: Option<alloy_primitives::B256>,
    ) -> Result<(), ConsensusError> {
        reth_ethereum_consensus::validate_block_post_execution(
            block,
            &chain_spec,
            &execution_output.result,
            None,
            block_access_list_hash,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use alloy_consensus::Header;
    use alloy_primitives::Bytes;
    use reth_chainspec::ChainSpec;
    use reth_errors::ConsensusError;
    use reth_ethereum_primitives::EthPrimitives;
    use reth_primitives_traits::SealedHeader;
    use rsp_primitives::genesis::Genesis;

    use super::BlockValidator;

    #[test]
    fn linea_chain_id_does_not_bypass_header_validation() {
        let genesis = r#"{"chainId":59144}"#.parse::<Genesis>().unwrap();
        let chain_spec = Arc::new(ChainSpec::try_from(&genesis).unwrap());
        let header = SealedHeader::seal_slow(Header {
            extra_data: Bytes::from(vec![0; 33]),
            ..Default::default()
        });

        let error = EthPrimitives::validate_header(&header, chain_spec).unwrap_err();

        assert!(matches!(error, ConsensusError::ExtraDataExceedsMax { .. }));
    }
}

#[cfg(test)]
mod pre_execution_tests {
    use std::sync::Arc;

    use alloy_consensus::{Block, BlockBody, Header, EMPTY_OMMER_ROOT_HASH, EMPTY_ROOT_HASH};
    use alloy_primitives::B256;
    use reth_chainspec::{ChainSpecBuilder, EthereumHardfork, ForkCondition};
    use reth_consensus::ConsensusError;
    use reth_ethereum_primitives::EthPrimitives;
    use reth_primitives_traits::{proofs, RecoveredBlock};

    use super::BlockValidator;

    #[test]
    fn checks_withdrawals_across_shanghai_activation() {
        let chain_spec = Arc::new(
            ChainSpecBuilder::mainnet()
                .paris_activated()
                .with_fork(EthereumHardfork::Shanghai, ForkCondition::Timestamp(100))
                .build(),
        );
        let mut block = Block {
            header: Header {
                timestamp: 99,
                gas_limit: 30_000_000,
                base_fee_per_gas: Some(1),
                ..Default::default()
            },
            body: BlockBody::default(),
        };
        let validate = |block| {
            EthPrimitives::validate_block(
                &RecoveredBlock::new_unhashed(block, vec![]),
                chain_spec.clone(),
            )
        };

        validate(block.clone()).unwrap();
        block.body.withdrawals = Some(Default::default());
        assert!(matches!(validate(block.clone()), Err(ConsensusError::WithdrawalsRootUnexpected)));

        block.header.timestamp = 100;
        block.header.withdrawals_root = Some(proofs::calculate_withdrawals_root(&[]));
        validate(block.clone()).unwrap();
        block.header.withdrawals_root = Some(B256::ZERO);
        assert!(matches!(validate(block), Err(ConsensusError::BodyWithdrawalsRootDiff(_))));
    }

    #[test]
    fn rejects_blob_gas_mismatch_before_execution() {
        let header = Header {
            ommers_hash: EMPTY_OMMER_ROOT_HASH,
            transactions_root: EMPTY_ROOT_HASH,
            gas_limit: 30_000_000,
            base_fee_per_gas: Some(1),
            withdrawals_root: Some(proofs::calculate_withdrawals_root(&[])),
            blob_gas_used: Some(131_072),
            excess_blob_gas: Some(0),
            parent_beacon_block_root: Some(B256::ZERO),
            ..Default::default()
        };
        let block = RecoveredBlock::new_unhashed(
            Block {
                header,
                body: BlockBody {
                    transactions: vec![],
                    ommers: vec![],
                    withdrawals: Some(Default::default()),
                },
            },
            vec![],
        );
        let chain_spec = Arc::new(ChainSpecBuilder::mainnet().cancun_activated().build());

        let error = EthPrimitives::validate_block(&block, chain_spec).unwrap_err();

        assert!(matches!(error, ConsensusError::BlobGasUsedDiff(_)));
    }
}
