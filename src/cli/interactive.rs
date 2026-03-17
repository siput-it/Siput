use std::io;
use std::sync::{atomic::Ordering, Arc};
use std::time::{Duration, Instant};

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use parking_lot::{Mutex, RwLock};

use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Span, Spans};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::{backend::Backend, Frame, Terminal};

use crate::core::transaction::{Address, Transaction};
use crate::node::NodeRuntime;
use crate::wallet::wallet::Wallet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Dashboard,
    Transactions,
    SmartContracts,
    SDK,
    Wallet,
    Mining,
    Network,
    Explorer,
    Settings,
    Logs,
    Peers,
    Exit,
}

pub struct AppState {
    pub current_screen: Screen,
    pub input_buffer: String,
    pub node_online: bool,
    pub peers_count: usize,
    pub hashrate_mhs: f64,
    pub wallet_balance: f64,
    pub block_height: u64,
    pub main_text: String,
    pub wallet: Wallet,
    pub wallet_address: Address,
}

impl Default for AppState {
    fn default() -> Self {
        let wallet = Wallet::new();
        let wallet_address = parse_wallet_address(&wallet).unwrap_or([0u8; 20]);
        Self {
            current_screen: Screen::Dashboard,
            input_buffer: String::new(),
            node_online: false,
            peers_count: 0,
            hashrate_mhs: 0.0,
            wallet_balance: 0.0,
            block_height: 0,
            main_text: "Welcome to Siput node dashboard.".into(),
            wallet,
            wallet_address,
        }
    }
}

fn parse_wallet_address(wallet: &Wallet) -> Option<Address> {
    let trimmed = wallet.address.strip_prefix("spt")?;
    let bytes = hex::decode(trimmed).ok()?;
    if bytes.len() != 20 {
        return None;
    }
    let mut addr = [0u8; 20];
    addr.copy_from_slice(&bytes);
    Some(addr)
}

pub struct InteractiveCli {
    node: Arc<RwLock<Option<Arc<NodeRuntime>>>>,
    node_handle: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

impl InteractiveCli {
    pub fn new() -> Self {
        Self {
            node: Arc::new(RwLock::new(None)),
            node_handle: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn run(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.run_tui().await
    }

    async fn run_tui(&self) -> Result<(), Box<dyn std::error::Error>> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        let mut app = AppState::default();
        let mut last_tick = Instant::now();

        loop {
            terminal.draw(|f| self.render(f, &app))?;

            let timeout = Duration::from_millis(10);
            if event::poll(timeout)? {
                if let Event::Key(key) = event::read()? {
                    match key.code {
                        KeyCode::Char(c) if c.is_ascii_digit() => {
                            app.input_buffer.push(c);
                        }
                        KeyCode::Backspace => {
                            app.input_buffer.pop();
                        }
                        KeyCode::Enter => {
                            self.route_input(&mut app).await?;
                            app.input_buffer.clear();
                        }
                        KeyCode::Esc => {
                            app.current_screen = Screen::Dashboard;
                            app.main_text = "Back to dashboard".into();
                            app.input_buffer.clear();
                        }
                        _ => {}
                    }
                }
            }

            if last_tick.elapsed() >= Duration::from_millis(200) {
                self.refresh_state(&mut app).await;
                last_tick = Instant::now();
            }

            if app.current_screen == Screen::Exit {
                break;
            }
        }

        disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture
        )?;
        terminal.show_cursor()?;

        Ok(())
    }

    async fn route_input(&self, app: &mut AppState) -> Result<(), Box<dyn std::error::Error>> {
        let cmd = app.input_buffer.trim();

        if app.current_screen == Screen::Dashboard {
            let text = match cmd {
                "1" => {
                    app.current_screen = Screen::Transactions;
                    "Transactions: 1.Transfer 2.Balance 3.Address 4.Back"
                }
                "2" => {
                    app.current_screen = Screen::SmartContracts;
                    "Smart Contracts: 1.Deploy 2.Call 3.Query 4.Back"
                }
                "3" => {
                    app.current_screen = Screen::SDK;
                    "SDK: 1.GenWallet 2.SignTx 3.Verify 4.Back"
                }
                "4" => {
                    app.current_screen = Screen::Wallet;
                    "Wallet: 1.ShowAddr 2.CheckBal 3.Transfer 4.Back"
                }
                "5" => {
                    app.current_screen = Screen::Mining;
                    "Mining: 1.StartNode 2.StartMining 3.Status 4.Back"
                }
                "6" => {
                    app.current_screen = Screen::Network;
                    "Network: 1.Status 2.PeerStats 3.Ping 4.Back"
                }
                "7" => {
                    app.current_screen = Screen::Explorer;
                    "Explorer: 1.ListC 2.QueryC 3.TxLookup 4.Back"
                }
                "8" => {
                    app.current_screen = Screen::Settings;
                    "Settings: 1.Help 2.NodeCfg 3.RPCCfg 4.Back"
                }
                "9" => {
                    app.current_screen = Screen::Logs;
                    "Logs: 1.Show 2.Clear 3.Filter 4.Back"
                }
                "10" => {
                    app.current_screen = Screen::Peers;
                    "Peers: 1.Show 2.Disconnect 3.Reload 4.Back"
                }
                "11" => {
                    app.current_screen = Screen::Dashboard;
                    "Dashboard Overview"
                }
                "12" => {
                    app.current_screen = Screen::Exit;
                    "Exiting..."
                }
                _ => "Invalid command",
            };
            app.main_text = text.into();
            return Ok(());
        }

        let text = match app.current_screen {
            Screen::Transactions => match cmd {
                "1" => self.handle_transaction_transfer(app).await,
                "2" => self.handle_transaction_balance(app),
                "3" => format!("Wallet address: {}", app.wallet.address),
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Transactions action.".to_string(),
            },
            Screen::SmartContracts => match cmd {
                "1" => self.handle_contract_deploy(app),
                "2" => self.handle_contract_call(app),
                "3" => self.handle_contract_query(app),
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid SmartContracts action.".to_string(),
            },
            Screen::SDK => match cmd {
                "1" => {
                    app.wallet = Wallet::new();
                    app.wallet_address = parse_wallet_address(&app.wallet).unwrap_or([0u8; 20]);
                    format!("SDK wallet generated: {}", app.wallet.address)
                }
                "2" => {
                    let data = b"SDK demo";
                    match app.wallet.sign_message(data) {
                        Ok(sig) => format!("Signed message ({} bytes)", sig.len()),
                        Err(e) => format!("Signing failed: {}", e),
                    }
                }
                "3" => {
                    let data = b"SDK demo";
                    let sig = app.wallet.sign_message(data).unwrap_or_default();
                    match app.wallet.verify_signature(data, &sig) {
                        Ok(true) => "Signature verified".to_string(),
                        Ok(false) => "Signature invalid".to_string(),
                        Err(e) => format!("Verification failed: {}", e),
                    }
                }
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid SDK action.".to_string(),
            },
            Screen::Wallet => match cmd {
                "1" => format!("Wallet address: {}", app.wallet.address),
                "2" => self.handle_wallet_check_balance(app),
                "3" => self.handle_wallet_transfer(app).await,
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Wallet action.".to_string(),
            },
            Screen::Mining => match cmd {
                "1" => {
                    let _ = self.start_node().await;
                    "Start node requested.".to_string()
                }
                "2" => {
                    let _ = self.start_mining().await;
                    "Start mining requested.".to_string()
                }
                "3" => {
                    let info = self.node_status();
                    app.main_text = info;
                    return Ok(());
                }
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Mining action.".to_string(),
            },
            Screen::Network => match cmd {
                "1" => self.handle_network_status(),
                "2" => self.handle_network_peer_stats(),
                "3" => self.handle_network_ping(),
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Network action.".to_string(),
            },
            Screen::Explorer => match cmd {
                "1" => self.handle_explorer_list_contracts(app),
                "2" => self.handle_explorer_query_contract(app),
                "3" => self.handle_explorer_tx_lookup(app),
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Explorer action.".to_string(),
            },
            Screen::Settings => match cmd {
                "1" => "Usage: choose menu entries and press Enter".to_string(),
                "2" => "Node config: defaults loaded".to_string(),
                "3" => "RPC config: using 127.0.0.1:3000".to_string(),
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Settings action.".to_string(),
            },
            Screen::Logs => match cmd {
                "1" => "Logs are available in console output".to_string(),
                "2" => "Clear logs is not supported in this interface".to_string(),
                "3" => "Filter logs is not implemented".to_string(),
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Logs action.".to_string(),
            },
            Screen::Peers => match cmd {
                "1" => self.handle_peer_show(),
                "2" => self.handle_peer_disconnect(),
                "3" => self.handle_peer_reload().await,
                "4" => {
                    app.current_screen = Screen::Dashboard;
                    "Back to dashboard.".to_string()
                }
                _ => "Invalid Peers action.".to_string(),
            },
            _ => "Unknown state.".to_string(),
        };

        app.main_text = text;
        Ok(())
    }

    async fn handle_transaction_transfer(&self, app: &mut AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let to_address: Address = [0xFF; 20];
            let nonce = node.get_nonce(&app.wallet_address);
            let mut tx =
                Transaction::new_transfer(app.wallet_address, to_address, 1, nonce, 21_000, 1);

            if let Err(err) = tx.sign(&app.wallet.private_key) {
                return format!("Failed to sign transaction: {}", err);
            }

            match node.add_transaction(tx).await {
                Ok(_) => "Transfer: transaction added to mempool".to_string(),
                Err(err) => format!("Transfer failed: {}", err),
            }
        } else {
            "Node is not running. Start node first.".to_string()
        }
    }

    fn handle_transaction_balance(&self, app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let balance = node.get_balance(&app.wallet_address);
            format!("Wallet balance: {} SPT", balance)
        } else {
            "Node is not running".to_string()
        }
    }

    fn handle_wallet_check_balance(&self, app: &AppState) -> String {
        self.handle_transaction_balance(app)
    }

    async fn handle_wallet_transfer(&self, app: &mut AppState) -> String {
        self.handle_transaction_transfer(app).await
    }

    fn handle_contract_deploy(&self, _app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let mut contract_address: [u8; 20] = [0u8; 20];
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            contract_address[..8].copy_from_slice(&timestamp.to_le_bytes());
            let contract_code = vec![0x00, 0x01, 0x02, 0x03];

            let mut contract_registry = node.contract_registry.lock();
            match contract_registry.register_contract(contract_address, contract_code) {
                Ok(_) => format!("Deployed contract at {}", hex::encode(contract_address)),
                Err(err) => format!("Contract deploy failed: {}", err),
            }
        } else {
            "Node is not running".to_string()
        }
    }

    fn handle_contract_call(&self, _app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let contract_list = node.contract_registry.lock().list_all_contracts();
            match contract_list {
                Ok(contracts) => {
                    if let Some(contract) = contracts.first() {
                        let mut registry = node.contract_registry.lock();
                        let res = registry.add_metadata(contract.address, b"last_called".to_vec());
                        if let Err(err) = res {
                            format!("Contract call failed: {}", err)
                        } else {
                            format!("Called contract at {}", hex::encode(contract.address))
                        }
                    } else {
                        "No contracts available to call".to_string()
                    }
                }
                Err(err) => format!("Failed to query contracts: {}", err),
            }
        } else {
            "Node is not running".to_string()
        }
    }

    fn handle_contract_query(&self, _app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let contract_list = node.contract_registry.lock().list_all_contracts();
            match contract_list {
                Ok(contracts) => {
                    if contracts.is_empty() {
                        "No contracts found".to_string()
                    } else {
                        let first = &contracts[0];
                        format!(
                            "Contract {} loaded: {} bytes",
                            hex::encode(first.address),
                            first.bytecode.len()
                        )
                    }
                }
                Err(err) => format!("Query failed: {}", err),
            }
        } else {
            "Node is not running".to_string()
        }
    }

    fn handle_network_status(&self) -> String {
        if let Some(node) = self.node.read().as_ref() {
            format!(
                "Node peers: {} | mempool: {}",
                node.get_peer_count(),
                node.get_mempool_size()
            )
        } else {
            "Node offline".to_string()
        }
    }

    fn handle_network_peer_stats(&self) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let peers = node.discovery_manager.get_connected_peer_ids();
            format!("Connected peers: {}", peers.len())
        } else {
            "Node offline".to_string()
        }
    }

    fn handle_network_ping(&self) -> String {
        "Ping executed (simulated)".to_string()
    }

    fn handle_explorer_list_contracts(&self, _app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            match node.contract_registry.lock().list_all_contracts() {
                Ok(contracts) => format!("Contracts indexed: {}", contracts.len()),
                Err(err) => format!("Explorer failed: {}", err),
            }
        } else {
            "Node offline".to_string()
        }
    }

    fn handle_explorer_query_contract(&self, _app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            match node.contract_registry.lock().list_all_contracts() {
                Ok(contracts) => {
                    if let Some(c) = contracts.first() {
                        format!(
                            "Contract {} size {}",
                            hex::encode(c.address),
                            c.bytecode.len()
                        )
                    } else {
                        "No contract deployed".to_string()
                    }
                }
                Err(err) => format!("Explorer query failed: {}", err),
            }
        } else {
            "Node offline".to_string()
        }
    }

    fn handle_explorer_tx_lookup(&self, _app: &AppState) -> String {
        if let Some(node) = self.node.read().as_ref() {
            format!("Mempool count: {}", node.get_mempool_size())
        } else {
            "Node offline".to_string()
        }
    }

    fn handle_peer_show(&self) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let peers = node.discovery_manager.get_connected_peer_ids();
            format!("Peers: {}", peers.join(", "))
        } else {
            "Node offline".to_string()
        }
    }

    fn handle_peer_disconnect(&self) -> String {
        "Peer disconnect requires P2P layer; not active.".to_string()
    }

    async fn handle_peer_reload(&self) -> String {
        if let Some(node) = self.node.read().as_ref() {
            match node.discovery_manager.discover_from_dns().await {
                Ok(found) => format!("Discovered {} peers", found.len()),
                Err(err) => format!("Reload peers failed: {}", err),
            }
        } else {
            "Node offline".to_string()
        }
    }

    async fn refresh_state(&self, app: &mut AppState) {
        app.node_online = self.node.read().is_some();
        app.peers_count = if let Some(node) = self.node.read().as_ref() {
            node.get_peer_count() as usize
        } else {
            0
        };
        app.hashrate_mhs = if let Some(node) = self.node.read().as_ref() {
            node.get_hash_rate() / 1_000_000.0
        } else {
            0.0
        };
        app.wallet_balance = if let Some(node) = self.node.read().as_ref() {
            node.get_balance(&app.wallet_address) as f64
        } else {
            0.0
        };
        app.block_height = if let Some(node) = self.node.read().as_ref() {
            node.blockdag
                .read()
                .get_tip_blocks()
                .iter()
                .map(|b| b.header.chain_height)
                .max()
                .unwrap_or(0)
        } else {
            0
        };

        if app.current_screen == Screen::Dashboard {
            app.main_text = "Dashboard Overview".into();
        }
    }

    fn render<T: Backend>(&self, f: &mut Frame<T>, app: &AppState) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .margin(1)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(5),
                Constraint::Length(6),
                Constraint::Length(1),
            ])
            .split(f.size());

        self.render_status_bar(f, app, chunks[0]);
        self.render_main_panel(f, app, chunks[1]);
        self.render_menu(f, chunks[2]);
        self.render_input(f, chunks[3], app);
    }

    fn render_status_bar<B: Backend>(
        &self,
        f: &mut Frame<B>,
        app: &AppState,
        area: ratatui::layout::Rect,
    ) {
        let status = format!(
            "Node Status: {} | Peers: {} | Hashrate: {:.2} MH/s | Wallet: {:.2} SPT | Block: {}",
            if app.node_online { "ONLINE" } else { "OFFLINE" },
            app.peers_count,
            app.hashrate_mhs,
            app.wallet_balance,
            app.block_height
        );
        let para = Paragraph::new(status)
            .style(Style::default().fg(Color::Cyan))
            .alignment(Alignment::Center);
        f.render_widget(para, area);
    }

    fn render_main_panel<B: Backend>(
        &self,
        f: &mut Frame<B>,
        app: &AppState,
        area: ratatui::layout::Rect,
    ) {
        let title = match app.current_screen {
            Screen::Dashboard => "DASHBOARD OVERVIEW",
            Screen::Transactions => "TRANSACTIONS MODULE",
            Screen::SmartContracts => "SMART CONTRACT ENGINE",
            Screen::SDK => "SDK TOOLS",
            Screen::Wallet => "WALLET MANAGER",
            Screen::Mining => "MINING OPERATIONS",
            Screen::Network => "NETWORK MONITOR",
            Screen::Explorer => "EXPLORER",
            Screen::Settings => "SETTINGS",
            Screen::Logs => "LOGS",
            Screen::Peers => "PEERS",
            Screen::Exit => "EXIT",
        };

        let text = vec![
            Spans::from(Span::styled(
                title,
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )),
            Spans::from(Span::raw("")),
            Spans::from(Span::raw(&app.main_text)),
        ];

        let block = Paragraph::new(text)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(Span::styled(title, Style::default().fg(Color::Cyan))),
            )
            .alignment(Alignment::Center);
        f.render_widget(block, area);
    }

    fn render_menu<B: Backend>(&self, f: &mut Frame<B>, area: ratatui::layout::Rect) {
        let menu_text = "1.Tx        2.Contract        3.SDK        4.Wallet\n5.Mining    6.Network         7.Explorer   8.Settings\n9.Logs      10.Peers          11.Home      12.Exit";
        let menu = Paragraph::new(Spans::from(vec![Span::styled(
            menu_text,
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(Span::styled("MENU", Style::default().fg(Color::Yellow))),
        )
        .alignment(Alignment::Center);
        f.render_widget(menu, area);
    }

    fn render_input<B: Backend>(
        &self,
        f: &mut Frame<B>,
        area: ratatui::layout::Rect,
        app: &AppState,
    ) {
        let command = format!("Command: {}", app.input_buffer);
        let para = Paragraph::new(Spans::from(vec![Span::raw(command)]))
            .style(Style::default().fg(Color::White));
        f.render_widget(para, area);
    }

    fn node_status(&self) -> String {
        if let Some(node) = self.node.read().as_ref() {
            let dag = node.blockdag.read();
            let height = dag
                .get_tip_blocks()
                .iter()
                .map(|b| b.header.chain_height)
                .max()
                .unwrap_or(0);
            format!(
                "Node status: running | block {} | peers {}",
                height,
                node.get_peer_count()
            )
        } else {
            "Node is stopped".to_string()
        }
    }

    async fn start_node(&self) -> Result<(), Box<dyn std::error::Error>> {
        if self.node.read().is_some() {
            return Ok(());
        }
        let node = Arc::new(NodeRuntime::new().await?);
        let node_clone = node.clone();
        let handle = tokio::spawn(async move {
            if let Err(e) = node_clone.run().await {
                eprintln!("Node runtime error: {}", e);
            }
        });
        *self.node_handle.lock() = Some(handle);
        *self.node.write() = Some(node);
        Ok(())
    }

    async fn start_mining(&self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(node) = self.node.read().as_ref() {
            node.start_mining().await?;
        }
        Ok(())
    }

    #[allow(dead_code)]
    async fn show_node_status(&self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(node) = self.node.read().as_ref() {
            let dag = node.blockdag.read();
            let height = dag
                .get_tip_blocks()
                .iter()
                .map(|b| b.header.chain_height)
                .max()
                .unwrap_or(0);
            let peer_count = node.get_peer_count();
            let mempool_size = node.get_mempool_size();
            let online = node.mining_enabled.load(Ordering::Relaxed);
            println!(
                "Node status: height={}, peers={}, mempool={}, mining={}",
                height, peer_count, mempool_size, online
            );
        }
        Ok(())
    }
}
