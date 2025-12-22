use std::collections::HashSet;
use async_trait::async_trait;
use thiserror::Error;

pub enum Category {
    Spot,
    Linear,
}

#[derive(Debug, Clone, Copy)]
pub enum Order {
    MarketBuy { quote: f64, },
    MarketSell { quote: f64, },
    LimitBuy { price: f64, quote: f64, },
    LimitSell { price: f64, quote: f64, },
}

pub struct Ticker {
    pub symbol: String,
    pub last_price: f64,
}

#[derive(Error, Debug)]
pub enum ExchangeError {
    #[error("Uknown error")]
    Uknown,
    #[error("API error: {0}")]
    Api(String),
    #[error("HTTP error")]
    Http(#[from] reqwest::Error),
    #[error("Parse error")]
    Parse,
}

#[async_trait]
pub trait Client: Send + Sync  {
    // запросить баланс
    async fn get_balance(
        &self,
        coin: &str,
    ) -> Result<f64, ExchangeError>;

    // Запросить последние данные по тикеру
    async fn get_ticker(
        &self, 
        ticker: &str,
        category: Category,
    ) -> Result<Ticker, ExchangeError>;

    // Запросить последние данные по всем тикерам
    async fn get_tickers(&self) -> Result<HashSet<Ticker>, ExchangeError>;

    // Выставить заявку
    async fn make_order(
        &self,
        ticker: &str,
        order: Order,
        category: Category,
    ) -> Result<String, ExchangeError>;
}

impl Ticker {
    pub fn new(symbol: String, last_price: f64) -> Ticker {
        Ticker { symbol: symbol, last_price: last_price }
    }
}
