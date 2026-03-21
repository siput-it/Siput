/// Abstraction for storage engine operations to decouple from local store implementation.
pub trait StorageEngine: Send + Sync {
    fn insert_block(&self, block: crate::core::Block) -> Result<(), String>;
    fn get_block(&self, hash: &crate::core::BlockHash) -> Option<crate::core::Block>;
    fn block_exists(&self, hash: &crate::core::BlockHash) -> bool;
}
