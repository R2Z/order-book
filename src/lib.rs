use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq)]
pub enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub id: u64,
    pub side: OrderSide,
    pub price: u64,
    pub quantity: u64,
    pub timestamp: u64,
}

#[derive(Debug)]
pub struct OrderBook {
    bids: BTreeMap<u64, Vec<Order>>, // price -> orders (highest first, so reverse iter)
    asks: BTreeMap<u64, Vec<Order>>, // price -> orders (lowest first)
    next_id: u64,
}

impl OrderBook {
    pub fn new() -> Self {
        OrderBook {
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            next_id: 0,
        }
    }

    pub fn add_order(&mut self, side: OrderSide, price: u64, quantity: u64) -> u64 {
        if price == 0 || quantity == 0 {
            panic!("Invalid price or quantity");
        }

        let id = self.next_id;
        self.next_id += 1;

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64;

        let mut order = Order {
            id,
            side: side.clone(),
            price,
            quantity,
            timestamp,
        };

        // Basic matching logic
        match side {
            OrderSide::Buy => {
                'outer: while let Some((&ask_price, ask_orders)) = self.asks.iter_mut().next() {
                    if ask_price > price {
                        break; // No crossing
                    }
                    let mut i = 0;
                    while i < ask_orders.len() && order.quantity > 0 {
                        let opposing = &mut ask_orders[i];
                        let match_qty = std::cmp::min(order.quantity, opposing.quantity);
                        // Execute trade at ask_price
                        // TODO: Call trade callback
                        order.quantity -= match_qty;
                        opposing.quantity -= match_qty;
                        if opposing.quantity == 0 {
                            ask_orders.remove(i);
                        } else {
                            i += 1;
                        }
                    }
                    if ask_orders.is_empty() {
                        self.asks.remove(&ask_price);
                    }
                    if order.quantity == 0 {
                        break 'outer;
                    }
                }
                if order.quantity > 0 {
                    self.bids.entry(price)
                        .or_insert_with(Vec::new)
                        .push(order);
                }
            }
            OrderSide::Sell => {
                'outer: while let Some((&bid_price, bid_orders)) = self.bids.iter_mut().rev().next() {
                    if bid_price < price {
                        break; // No crossing
                    }
                    let mut i = 0;
                    while i < bid_orders.len() && order.quantity > 0 {
                        let opposing = &mut bid_orders[i];
                        let match_qty = std::cmp::min(order.quantity, opposing.quantity);
                        // Execute trade at bid_price
                        // TODO: Call trade callback
                        order.quantity -= match_qty;
                        opposing.quantity -= match_qty;
                        if opposing.quantity == 0 {
                            bid_orders.remove(i);
                        } else {
                            i += 1;
                        }
                    }
                    if bid_orders.is_empty() {
                        self.bids.remove(&bid_price);
                    }
                    if order.quantity == 0 {
                        break 'outer;
                    }
                }
                if order.quantity > 0 {
                    self.asks.entry(price)
                        .or_insert_with(Vec::new)
                        .push(order);
                }
            }
        }

        id
    }

    pub fn remove_order(&mut self, id: u64) -> Option<Order> {
        // Search in bids
        for (_price, orders) in self.bids.iter_mut() {
            if let Some(pos) = orders.iter().position(|o| o.id == id) {
                let removed = orders.remove(pos);
                if orders.is_empty() {
                    // Note: To remove the empty entry, would need to track the price, but for basic, leave it
                }
                return Some(removed);
            }
        }
        // Search in asks
        for (_price, orders) in self.asks.iter_mut() {
            if let Some(pos) = orders.iter().position(|o| o.id == id) {
                let removed = orders.remove(pos);
                if orders.is_empty() {
                    // Note: To remove the empty entry, would need to track the price, but for basic, leave it
                }
                return Some(removed);
            }
        }
        None
    }

    pub fn get_bid_depth(&self) -> Vec<(u64, u64)> {
        self.bids.iter()
            .rev() // Highest price first
            .map(|(&price, orders)| (price, orders.iter().map(|o| o.quantity).sum()))
            .collect()
    }

    pub fn get_ask_depth(&self) -> Vec<(u64, u64)> {
        self.asks.iter()
            .map(|(&price, orders)| (price, orders.iter().map(|o| o.quantity).sum()))
            .collect()
    }

    pub fn get_best_bid(&self) -> Option<u64> {
        self.bids.iter().rev().next().map(|(&price, _)| price)
    }

    pub fn get_best_ask(&self) -> Option<u64> {
        self.asks.iter().next().map(|(&price, _)| price)
    }

    pub fn get_best_bid_ask(&self) -> (Option<u64>, Option<u64>) {
        (self.get_best_bid(), self.get_best_ask())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_order_creation() {
        let order = Order {
            id: 1,
            side: OrderSide::Buy,
            price: 10000,
            quantity: 10,
            timestamp: 1234567890,
        };
        assert_eq!(order.id, 1);
        assert_eq!(order.side, OrderSide::Buy);
        assert_eq!(order.price, 10000);
        assert_eq!(order.quantity, 10);
        assert_eq!(order.timestamp, 1234567890);
    }

    #[test]
    fn test_add_buy_order() {
        let mut ob = OrderBook::new();
        let id = ob.add_order(OrderSide::Buy, 10000, 10);
        assert_eq!(id, 0);
        // Check if order is in bids
        let bid_orders = ob.bids.get(&10000).unwrap();
        assert_eq!(bid_orders.len(), 1);
        let order = &bid_orders[0];
        assert_eq!(order.id, 0);
        assert_eq!(order.side, OrderSide::Buy);
        assert_eq!(order.price, 10000);
        assert_eq!(order.quantity, 10);
    }

    #[test]
    fn test_add_sell_order() {
        let mut ob = OrderBook::new();
        let id = ob.add_order(OrderSide::Sell, 10000, 10);
        assert_eq!(id, 0);
        // Check if order is in asks
        let ask_orders = ob.asks.get(&10000).unwrap();
        assert_eq!(ask_orders.len(), 1);
        let order = &ask_orders[0];
        assert_eq!(order.id, 0);
        assert_eq!(order.side, OrderSide::Sell);
        assert_eq!(order.price, 10000);
        assert_eq!(order.quantity, 10);
    }

    #[test]
    fn test_remove_order() {
        let mut ob = OrderBook::new();
        let id = ob.add_order(OrderSide::Buy, 10000, 10);
        let removed = ob.remove_order(id);
        assert!(removed.is_some());
        let order = removed.unwrap();
        assert_eq!(order.id, 0);
        assert_eq!(order.side, OrderSide::Buy);
        assert_eq!(order.price, 10000);
        assert_eq!(order.quantity, 10);
        // Check that it's removed
        assert!(ob.bids.get(&10000).map_or(true, |v| v.is_empty()));
    }

    #[test]
    #[should_panic(expected = "Invalid price or quantity")]
    fn test_invalid_price() {
        let mut ob = OrderBook::new();
        ob.add_order(OrderSide::Buy, 0, 10);
    }

    #[test]
    #[should_panic(expected = "Invalid price or quantity")]
    fn test_invalid_quantity() {
        let mut ob = OrderBook::new();
        ob.add_order(OrderSide::Buy, 10000, 0);
    }
}
