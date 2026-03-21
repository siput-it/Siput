use crate::contracts::contract_registry::ContractRegistry;
use crate::contracts::contract_storage::ContractStorage;
use crate::core::transaction::Transaction;
use crate::state::state_manager::StateManager;
use crate::vm::gas_meter::GasMeter;
use crate::vm::{RuntimeState, VmEngine, WasmRuntime};
use anyhow::Result;

/// Executor responsible for handling contract transactions and integrating
/// with the existing state manager.
pub struct ContractExecutor {
    pub state_manager: StateManager,
    pub registry: ContractRegistry,
    pub storage: ContractStorage,
    pub runtime: std::sync::Arc<dyn VmEngine>,
}

impl ContractExecutor {
    /// Create a new executor with a path to a persistent contract registry and default runtime.
    pub fn new(
        state_manager: StateManager,
        contract_registry_path: &str,
        contract_storage_path: &str,
    ) -> Result<Self, String> {
        Self::new_with_runtime(
            state_manager,
            contract_registry_path,
            contract_storage_path,
            std::sync::Arc::new(WasmRuntime::new()),
        )
    }

    /// Create a new executor with a custom runtime implementation.
    pub fn new_with_runtime(
        state_manager: StateManager,
        contract_registry_path: &str,
        contract_storage_path: &str,
        runtime: std::sync::Arc<dyn VmEngine>,
    ) -> Result<Self, String> {
        Ok(Self {
            registry: ContractRegistry::new(contract_registry_path)?,
            storage: ContractStorage::new(contract_storage_path),
            runtime,
            state_manager,
        })
    }

    /// Handle a transaction of any supported type.
    /// Execute a transaction and return the amount of gas actually used.  The
    /// caller (e.g. `TransactionExecutor`) can then calculate the fee and
    /// credit it appropriately.
    pub fn execute_transaction(&mut self, tx: &Transaction) -> Result<u64, String> {
        match &tx.payload {
            crate::core::transaction::TxPayload::Transfer { .. } => {
                // For simple transfers we assume the sender uses the entire gas
                // limit.  The fee deduction is handled inside `apply_transaction`.
                self.state_manager.apply_transaction(tx)?;
                Ok(tx.gas_limit)
            }
            crate::core::transaction::TxPayload::Coinbase { .. } => {
                Err("Coinbase transactions cannot be executed in contract executor".to_string())
            }
            crate::core::transaction::TxPayload::ContractDeploy {
                wasm_code,
                init_args,
            } => self.deploy_contract(tx, wasm_code.clone(), init_args.clone()),
            crate::core::transaction::TxPayload::ContractCall {
                contract_address,
                method,
                args,
            } => self.call_contract(tx, *contract_address, method.clone(), args.clone()),
        }
    }

    fn deploy_contract(
        &mut self,
        tx: &Transaction,
        wasm_code: Vec<u8>,
        _init_args: Vec<u8>,
    ) -> Result<u64, String> {
        // derive deterministic address from transaction hash (matches node/public API behavior)
        let tx_hash = tx.hash();
        let mut address = [0u8; 20];
        address.copy_from_slice(&tx_hash[0..20]);

        let gas_limit = tx.gas_limit;
        let state = RuntimeState {
            contract_address: address,
            caller: tx.from,
            block_height: 0,
            timestamp: 0,
            storage: Box::new(self.storage.clone()),
            gas_meter: GasMeter::new(gas_limit),
            memory_limiter: None,
        };
        let (mut store, instance) = self
            .runtime
            .instantiate_contract(&wasm_code, state, gas_limit)
            .map_err(|e| format!("WASM instantiate error: {}", e))?;

        let mut success = true;
        if let Some(init_func) = instance.get_func(&mut store, "init") {
            if let Err(_e) = init_func.call(&mut store, &[], &mut []) {
                success = false;
            }
        }

        let used = store.data().gas_meter.used.max(1);
        // charge fee
        let fee = used.saturating_mul(tx.gas_price);
        self.state_manager.deduct_fee(tx.from, fee)?;

        if success {
            // commit registry and storage updates
            self.registry
                .register_contract(address, wasm_code.clone())?;
            self.storage.initialize_contract(address)?;
            Ok(used)
        } else {
            Err("contract init failed".to_string())
        }
    }

    fn call_contract(
        &mut self,
        tx: &Transaction,
        contract_address: [u8; 20],
        method: String,
        _args: Vec<u8>,
    ) -> Result<u64, String> {
        let contract = self
            .registry
            .get_contract(&contract_address)
            .ok_or_else(|| "Contract not found".to_string())?;
        let bytecode = &contract.bytecode;

        let gas_limit = tx.gas_limit;
        let state = RuntimeState {
            contract_address,
            caller: tx.from,
            block_height: 0,
            timestamp: 0,
            storage: Box::new(self.storage.clone()),
            gas_meter: GasMeter::new(gas_limit),
            memory_limiter: None,
        };
        let (mut store, instance) = self
            .runtime
            .instantiate_contract(bytecode, state, gas_limit)
            .map_err(|e| format!("WASM instantiate error: {}", e))?;

        let result = self
            .runtime
            .call_function(&mut store, &instance, &method, &[]);
        let used = store.data().gas_meter.used.max(1);
        let fee = used.saturating_mul(tx.gas_price);
        self.state_manager.deduct_fee(tx.from, fee)?;

        result
            .map(|_| used)
            .map_err(|e| format!("Contract call failed: {}", e))
    }

    /// Execute contract method with given args
    pub fn execute_contract(&self, contract_address: &[u8; 20], method: &str, args: &[u8]) -> Result<Vec<u8>, String> {
        // Simplified implementation - in real code would load contract and execute
        // For now, return mock result
        Ok(vec![1, 2, 3])
    }
}

impl crate::VMExecutor for ContractExecutor {
    fn execute(&self, code: &[u8], args: &[u8]) -> Result<Vec<u8>, String> {
        // For decoupling, assume code is contract address or something
        // Simplified
        self.execute_contract(&[0u8; 20], "main", args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::transaction::{Address, Transaction};
    use rand::{thread_rng, Rng};
    use secp256k1::{Secp256k1, SecretKey};
    use sha2::Digest;

    fn create_signed_tx(
        from: Address,
        to: Address,
        amount: u64,
        nonce: u64,
        gas_limit: u64,
        gas_price: u64,
        privk: &SecretKey,
    ) -> Transaction {
        let mut tx = Transaction::new_transfer(from, to, amount, nonce, gas_limit, gas_price);
        tx.sign(privk).unwrap();
        tx
    }

    #[test]
    fn test_transfer_charges_full_gas() {
        let mut rng = thread_rng();
        let secp = Secp256k1::new();
        let mut priv_bytes = [0u8; 32];
        rng.fill(&mut priv_bytes);
        let privk = SecretKey::from_slice(&priv_bytes).unwrap();
        let pubk = privk.public_key(&secp);
        let pubhash = sha2::Sha256::digest(&pubk.serialize()[1..]);
        let from: Address = pubhash[12..32].try_into().unwrap();
        let to: Address = [2; 20];

        // Use separate DB paths for registry and storage to avoid conflicts during tests
        let registry_path = "./data/test_contracts_executor_registry.db";
        let storage_path = "./data/test_contracts_executor_storage.db";
        let mut executor = ContractExecutor::new(StateManager::new(), registry_path, storage_path)
            .expect("Should create executor");
        // Ensure sender has enough balance to cover transfer + gas
        executor
            .state_manager
            .state_tree
            .update_account(from, crate::state::state_tree::Account::new(100000, 0));

        let tx = create_signed_tx(from, to, 100, 0, 21000, 1, &privk);
        let used = executor
            .execute_transaction(&tx)
            .expect("tx should succeed");
        assert_eq!(used, 21000);
        // fee = 21000*1
        let sender_acc = executor.state_manager.get_account(&from).unwrap();
        assert_eq!(sender_acc.balance, 100000 - 100 - 21000);
        let recv_acc = executor.state_manager.get_account(&to).unwrap();
        assert_eq!(recv_acc.balance, 100);
    }

    #[test]
    fn test_contract_deploy_and_call_works() {
        let _ = std::fs::remove_dir_all("./data/test_contracts_executor_registry2.db");
        let _ = std::fs::remove_dir_all("./data/test_contracts_executor_storage2.db");
        let mut executor = ContractExecutor::new(
            StateManager::new(),
            "./data/test_contracts_executor_registry2.db",
            "./data/test_contracts_executor_storage2.db",
        )
        .expect("Should create executor");

        let from: Address = [1; 20];
        executor
            .state_manager
            .state_tree
            .update_account(from, crate::state::state_tree::Account::new(1_000_000, 0));

        let wat = "(module (func (export \"foo\") (nop)))";
        let wasm = wat::parse_str(wat).unwrap();
        let deploy_tx = crate::core::transaction::Transaction::new_deploy(from, wasm.clone(), vec![], 0, 100000, 1);
        let deployed_gas = executor.execute_transaction(&deploy_tx).expect("deploy should succeed");

        assert!(deployed_gas > 0);

        let contract_address: [u8; 20] = deploy_tx.hash()[0..20].try_into().unwrap();
        let call_tx = crate::core::transaction::Transaction::new_call(from, contract_address, "foo".to_string(), vec![], 1, 100000, 1);
        let call_gas = executor.execute_transaction(&call_tx).expect("call should succeed");
        assert!(call_gas > 0);
    }
}

