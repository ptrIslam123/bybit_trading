// src/main.rs
use chrono::{DateTime, Utc};
use reqwest;
use ring::hmac;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const HOST: &str = "https://api-testnet.bybit.com";
const TOP5: &[&str] = &["BTCUSDT", "ETHUSDT", "BNBUSDT", "XRPUSDT", "ADAUSDT"];

// ---------- JSON-модели (camelCase как у Bybit) ----------
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Resp {
    ret_code: i32,
    ret_msg: String,
    result: ResultPart,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResultPart {
    list: Vec<Ticker>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ticker {
    symbol: String,
    last_price: String,
    bid1_price: String,
    ask1_price: String,
    volume24h: String,
    #[serde(default)]
    time: Option<String>,
}

pub fn read_keys() -> Result<(String, String), Box<dyn std::error::Error>> {
    let api   = std::fs::read_to_string("/home/islamkardanov/rust/trading/bybit_top5/resources/keys/api_key")?.trim().to_string();
    let secret= std::fs::read_to_string("/home/islamkardanov/rust/trading/bybit_top5/resources/keys/secret_api_key")?.trim().to_string();
    Ok((api, secret))
}

async fn get_tickers(client: &reqwest::Client) -> Result<HashMap<String, Ticker>, Box<dyn std::error::Error>> {
    let url = format!("{}/v5/market/tickers?category=spot", HOST);

    let resp: Resp = client.get(url).send().await?.json().await?;

    if resp.ret_code != 0 {
        eprintln!("Bybit error {}: {}", resp.ret_code, resp.ret_msg);
        return Err(format!("Bybit API error: code {}, message: {}", resp.ret_code, resp.ret_msg).into());
    }

    let map: HashMap<String, Ticker> = resp
        .result
        .list
        .into_iter()
        .map(|t| (t.symbol.clone(), t))
        .collect();

    Ok(map)
}

fn print_tickers(tickers: &HashMap<String, Ticker>) {
    println!(
        "{:<10} {:<12} {:<12} {:<12} {:<18} {:<20}",
        "Symbol", "Last", "Bid", "Ask", "24h Vol", "UTC Time"
    );

    for (symbol, t) in tickers {
        let ts = t
            .time
            .as_ref()
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(|millis| chrono::DateTime::<chrono::Utc>::from_timestamp_millis(millis))
            .unwrap_or_else(|| chrono::Utc::now())
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();

        println!(
            "{:<10} {:<12} {:<12} {:<12} {:<18} {:<20}",
            symbol,
            t.last_price,
            t.bid1_price,
            t.ask1_price,
            t.volume24h,
            ts
        );
    }
}


// ---------- рыночный BUY (10 USDT) ----------
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrderReq<'a> {
    category: &'a str,
    symbol: &'a str,
    side: &'a str,
    order_type: &'a str,
    qty: &'a str,
    market_unit: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrderResp {
    ret_code: i32,
    ret_msg: String,
    result: Option<serde_json::Value>,
}

/// Подпись Bybit (HMAC-SHA256 + hex)
fn sign(secret: &[u8], payload: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let sig = hmac::sign(&key, payload.as_bytes());
    data_encoding::HEXLOWER.encode(sig.as_ref())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TopUpReq<'a> {
    currency: &'a str,
    amount:   &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TopUpResp {
    ret_code: i32,
    ret_msg:  String,
}

async fn top_up_balance(
    client: &reqwest::Client,
    key: &str,
    secret: &str,
) -> Result<TopUpResp, Box<dyn std::error::Error>> {
    let body = serde_json::to_string(&TopUpReq {
        currency: "USDT",
        amount:   "50000",
    })?;

    let ts = Utc::now().timestamp_millis().to_string();
    let recv_window = "5000";
    let sig = sign(secret.as_bytes(), &format!("{}{}{}{}", ts, key, recv_window, body));

    let resp = client
        .post(format!("{}/v5/account/demo-apply-money", HOST))
        .header("Content-Type", "application/json")
        .header("X-BAPI-API-KEY", key)
        .header("X-BAPI-TIMESTAMP", &ts)
        .header("X-BAPI-RECV-WINDOW", recv_window)
        .header("X-BAPI-SIGN", &sig)
        .body(body)
        .send()
        .await?
        .json::<TopUpResp>()
        .await?;
    Ok(resp)
}

async fn place_market_buy(
    client: &reqwest::Client,
    key: &str,
    secret: &str,
    usdt: &str,
) -> Result<OrderResp, Box<dyn std::error::Error>> {
    // let body = serde_json::to_string(&OrderReq {
    //     category: "spot",
    //     symbol: "BTCUSDT",
    //     side: "Buy",
    //     order_type: "Market",
    //     qty: usdt,
    //     market_unit: Some("quote"),
    // })?;
    let body = serde_json::to_string(&OrderReq  {
        category: "linear",      // USDT-фьючерс
        symbol: "BTCUSDT",       // тот же тикер, но фьючерс
        side: "Buy",
        order_type: "Market",
        qty: "10",               // 10 контрактов ≈ 10 USDT
        market_unit: None,       // для linear не нужен
    })?;

    let ts = Utc::now().timestamp_millis().to_string();
    let recv_window = "5000";
    let pre_sign = format!("{}{}{}{}", ts, key, recv_window, body);
    let sig = sign(secret.as_bytes(), &pre_sign);

    let resp = client
        .post(format!("{}/v5/order/create", HOST))
        .header("Content-Type", "application/json")
        .header("X-BAPI-API-KEY", key)
        .header("X-BAPI-TIMESTAMP", &ts)
        .header("X-BAPI-RECV-WINDOW", recv_window)
        .header("X-BAPI-SIGN", &sig)
        .body(body)
        .send()
        .await?
        .json::<OrderResp>()
        .await?;
    Ok(resp)
}


// ---------- main ----------
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (api, secret) = read_keys()?;
    let client = reqwest::Client::new();

    // let top = top_up_balance(&client, &api, &secret).await?;
    // println!("Top-up: code={} msg={}", top.ret_code, top.ret_msg);

    let tickers = get_tickers(&client).await?;
    print_tickers(&tickers);          // ваш рабочий вывод


    
    // читаем ключи и покупаем
    
    let order = place_market_buy(&client, &api, &secret, "10").await?;
    println!("Market-BUY: code={} msg={}", order.ret_code, order.ret_msg);

    Ok(())
}