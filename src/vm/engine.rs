use anyhow::Result;

/// VM engine abstraction for smart contract and wasm execution.
pub trait VmEngine: Send + Sync {
    fn instantiate_contract(
        &self,
        bytecode: &[u8],
        state: crate::vm::RuntimeState,
        gas_limit: u64,
    ) -> Result<(wasmtime::Store<crate::vm::RuntimeState>, wasmtime::Instance)>;

    fn call_function(
        &self,
        store: &mut wasmtime::Store<crate::vm::RuntimeState>,
        instance: &wasmtime::Instance,
        func_name: &str,
        args: &[wasmtime::Val],
    ) -> Result<Box<[wasmtime::Val]>>;

    fn execute_contract(&self, contract_address: &[u8; 20], method: &str, args: &[u8]) -> Result<Vec<u8>, String>;
}
