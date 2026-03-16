pub mod dag_traversal;
pub mod blue_set;
pub mod ghostdag;
pub mod mining;
pub mod daa;
pub mod fee_market;
pub mod error;

pub use dag_traversal::DAGTraversal;
pub use blue_set::{BlueSet, BlueSetStats, BlueSetManager, BlueSetConfig, BlueSetCache, BlueSetResult};
pub use ghostdag::{GHOSTDAGEngine, GHOSTDAGStats, GhostDagManager, GhostDagConfig, GhostDagResult, BlueWork};
pub use error::ConsensusError;

// expose reward + PoW helpers
pub use mining::{MiningManager, MiningConfig, MiningTemplate, MiningWorker, MiningState, MiningMetrics, MiningController, Consensus, BlockTemplate, calculate_expected_block_reward, RewardConfig, calculate_reward, meets_difficulty, CTS_GENESIS_ALLOCATION, CTS_MINING_SUPPLY, CTS_MAX_SUPPLY, select_mining_parents};
pub use daa::{calculate_next_difficulty, next_difficulty, DaaManager, DaaConfig, DaaWindow, DifficultyState};
pub use fee_market::{FeeMarket, FeeConfig, MempoolEntry, FeeEstimator, next_base_fee};
