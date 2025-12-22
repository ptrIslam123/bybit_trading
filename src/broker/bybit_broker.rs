use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ring::hmac;

use crate::broker;

pub struct BybitClient {
    client: reqwest::Client,
    host:   String,
    key:    String,
    secret: String,
}

impl BybitClient {
    pub fn new(host: String, key: String, secret: String) -> Self {
        Self { 
            client: reqwest::Client::new(), 
            host: host, 
            key, 
            secret 
        }
    }

    fn sign(&self, payload: &str) -> String {
        let key = hmac::Key::new(hmac::HMAC_SHA256, self.secret.as_bytes());
        let sig = hmac::sign(&key, payload.as_bytes());
        data_encoding::HEXLOWER.encode(sig.as_ref())
    }

    fn category2str(&self, category: broker::Category) -> &'static str {
        match category {
            broker::Category::Spot => "spot",
            broker::Category::Linear => "linear",
        }
    }
}

#[async_trait]
impl broker::Client for BybitClient {

    async fn get_balance(&self, coin: &str) -> Result<f64, broker::ExchangeError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct WalletBalanceResp {
            pub ret_code: i32,
            pub ret_msg: String,
            pub result: WalletResult,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct WalletResult {
            pub list: Vec<Account>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Account {
            pub coin: Vec<CoinBalance>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct CoinBalance {
            pub coin: String,
            pub wallet_balance: String,
        }

        let ts = Utc::now().timestamp_millis().to_string();
        let recv_window = "5000";
        let query = format!("accountType=UNIFIED&coin={}", coin);
        let pre_sign = format!("{}{}{}{}", ts, self.key, recv_window, query);
        let sig = self.sign(&pre_sign);

        let resp = self
            .client
            .get(format!("{}/v5/account/wallet-balance?{}", self.host, query))
            .header("X-BAPI-API-KEY", &self.key)
            .header("X-BAPI-TIMESTAMP", &ts)
            .header("X-BAPI-RECV-WINDOW", recv_window)
            .header("X-BAPI-SIGN", &sig)
            .send()
            .await
            .map_err(broker::ExchangeError::Http)?;

        let resp: WalletBalanceResp = resp
            .json()
            .await
            .map_err(broker::ExchangeError::Http)?;

        if resp.ret_code != 0 {
            return Err(broker::ExchangeError::Api(resp.ret_msg));
        }

        let balance_str = resp.result.list
            .get(0)
            .and_then(|acc| acc.coin.iter().find(|c| c.coin == *coin))
            .map(|c| &c.wallet_balance)
            .ok_or(broker::ExchangeError::Parse)?;

        balance_str
            .parse::<f64>()
            .map_err(|_| broker::ExchangeError::Parse)
    }

    async fn get_ticker(
        &self, 
        coin: &str, 
        category: broker::Category,
    ) -> Result<broker::Ticker, broker::ExchangeError> {
        #[derive(Debug, Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct TickerResp {
            pub ret_code: i32,
            pub ret_msg: String,
            pub result: TickerResult,
        }

        #[derive(Debug, Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct TickerResult {
            pub list: Vec<TickerStruct>,
        }

        #[derive(Debug, Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct TickerStruct {
            pub symbol:      String,
            #[serde(rename = "lastPrice")]
            pub last_price:  String,
        }

        let ts = Utc::now().timestamp_millis().to_string();
        let recv_window = "5000";
        let query = format!("category={}&symbol={}", self.category2str(category), coin);
        let pre_sign = format!("{}{}{}{}", ts, self.key, recv_window, query);
        let sig = self.sign(&pre_sign);

        let http_resp = self
            .client
            .get(format!("{}/v5/market/tickers?{}", self.host, query))
            .header("X-BAPI-API-KEY", &self.key)
            .header("X-BAPI-TIMESTAMP", &ts)
            .header("X-BAPI-RECV-WINDOW", recv_window)
            .header("X-BAPI-SIGN", &sig)
            .send()
            .await
            .map_err(broker::ExchangeError::Http)?;

        let resp: TickerResp = http_resp
            .json()
            .await
            .map_err(broker::ExchangeError::Http)?;

        if resp.ret_code != 0 {
            return Err(broker::ExchangeError::Api(resp.ret_msg));
        }

        let tick = resp.result.list
            .into_iter()
            .next()
            .ok_or(broker::ExchangeError::Parse)?;

        Ok(broker::Ticker::new(tick.symbol, tick.last_price.parse::<f64>().unwrap_or(0.0)))
    }

    async fn get_tickers(&self) -> Result<HashSet<broker::Ticker>, broker::ExchangeError> {
        Err(broker::ExchangeError::Uknown)
    }

    async fn make_order(
        &self, 
        symbol: &str, 
        order: broker::Order,
        category: broker::Category,
    ) -> Result<String, broker::ExchangeError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct OrderReq<'a> {
            category: &'a str,
            symbol: &'a str,
            side: &'a str,
            order_type: &'a str,
            qty: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            market_unit: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            price: Option<&'a str>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]  // ВАЖНО: Добавлено!
        struct Resp { 
            ret_code: i32, 
            ret_msg: String, 
            result: Option<serde_json::Value>,
        }

        let (side, order_type, qty_str, price_str, market_unit_str) = match order {
            broker::Order::MarketBuy { quote } => 
                ("Buy", "Market", quote.to_string(), None, Some("quote")),
            broker::Order::MarketSell { quote } => 
                ("Sell", "Market", quote.to_string(), None, Some("quote")),
            broker::Order::LimitBuy { price, quote } => 
                ("Buy", "Limit", quote.to_string(), Some(price.to_string()), None),
            broker::Order::LimitSell { price, quote } => 
                ("Sell", "Limit", quote.to_string(), Some(price.to_string()), None),
        };
        
        let category_str = self.category2str(category);
        let req = OrderReq {
            category: category_str,
            symbol: symbol,
            side: side,
            order_type: order_type,
            qty: &qty_str,
            market_unit: market_unit_str,
            price: price_str.as_ref().map(|s| s.as_str()),
        };

        let body = serde_json::to_string(&req).map_err(|_| broker::ExchangeError::Parse)?;
        println!("Request Body: {}", body);  // Для отладки
        
        let ts = Utc::now().timestamp_millis().to_string();
        let recv_window = "5000";
        let pre_sign = format!("{}{}{}{}", ts, self.key, recv_window, body);
        let sig = self.sign(&pre_sign);
        
        let http_resp = self
            .client
            .post(format!("{}/v5/order/create", self.host))
            .header("Content-Type", "application/json")
            .header("X-BAPI-API-KEY", &self.key)
            .header("X-BAPI-TIMESTAMP", &ts)
            .header("X-BAPI-RECV-WINDOW", recv_window)
            .header("X-BAPI-SIGN", &sig)
            .body(body)
            .send()
            .await
            .map_err(broker::ExchangeError::Http)?;

        let status = http_resp.status();
        println!("Status: {}", status);  // Для отладки
        
        // Если статус не 200, покажем текст ошибки
        if !status.is_success() {
            let error_text = http_resp
                .text()
                .await
                .unwrap_or_else(|_| "Cannot read error body".to_string());
            return Err(broker::ExchangeError::Api(format!("HTTP {}: {}", status, error_text)));
        }

        let resp: Resp = http_resp
            .json()
            .await
            .map_err(broker::ExchangeError::Http)?;

        println!("API Response: ret_code={}, ret_msg={}", resp.ret_code, resp.ret_msg);  // Для отладки

        if resp.ret_code != 0 {
            return Err(broker::ExchangeError::Api(resp.ret_msg));
        }
        
        Ok(resp
            .result
            .and_then(|r| r.get("orderId").and_then(|id| id.as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| format!("order_{}", uuid::Uuid::new_v4())))
    }
}
