mod broker;
use broker::{Client, BybitClient, Category, Order};

const HOST: &str = "https://api-testnet.bybit.com";

pub fn read_test_bybit_keys() -> Result<(String, String), Box<dyn std::error::Error>> {
    let key   = std::fs::read_to_string("/home/islamkardanov/rust/trading/bybit_trading/resources/keys/test/bybit/api_key")?
            .trim().to_string();
    let secret= std::fs::read_to_string("/home/islamkardanov/rust/trading/bybit_trading/resources/keys/test/bybit/secret_api_key")?
            .trim().to_string();
    Ok((key, secret))
}

// ---------- main ----------
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (key, secret) = read_test_bybit_keys()?;
    let bybit = BybitClient::new(
        HOST.to_string(),
        key,
        secret,
    );

    {
        let balance = bybit.get_balance("USDT").await?;
        println!("balance: {} USDT", balance);
    }

    {
        let balance = bybit.get_balance("BTC").await?;
        println!("balance: {} BTC", balance);
    }

    {
        let btc_spot = bybit.get_ticker("BTCUSDT", Category::Spot).await?;
        println!("[SPOT] coin: {} last: {}", btc_spot.symbol, btc_spot.last_price);

        let btc_linear = bybit.get_ticker("BTCUSDT", Category::Linear).await?;
        println!("[LINEAR] coin: {} last: {}", btc_linear.symbol, btc_linear.last_price);
    }

    {
        let quote = 0.001;
        let order_id = bybit.make_order("BTCUSDT", broker::Order::MarketBuy { quote: (quote) }, Category::Linear).await?;
        println!("[LINEAR] make order: id={}, quote={}", order_id, quote);
    }

    {
        let balance = bybit.get_balance("USDT").await?;
        println!("balance: {} USDT", balance);
    }

    {
        let balance = bybit.get_balance("BTC").await?;
        println!("balance: {} BTC", balance);
    }


    Ok(())
}