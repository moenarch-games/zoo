//! Animal acquisition modes (#110, slice 110b).
//!
//! **Welcoming catalog (default).** A park without an animal market adopts any unlocked species
//! for free, at once and without stock limits; habitat suitability (room, compatibility, fence,
//! staffing, quarantine) still applies through the arrival rules. Rehoming pays nothing.
//! Default creative and keeper parks never carry a market.
//!
//! **Animal market (optional challenge rule).** Only a scenario that declares `animal_market`
//! creates one, the way `containment_incidents` opts a park into incidents. Its rules:
//!
//! - **Prices.** Each adoption costs the offer's price per animal, or the species' catalog
//!   purchase cost when the offer names none or the species has no offer.
//! - **Stock.** An offer with `stock` limits how many animals of that species the market still
//!   has; adopting takes them out of stock for good. Rehoming never returns stock, so
//!   adopt/rehome cycles cannot mint animals. Species without stock are unlimited.
//! - **Reservations.** A stocked species can be reserved: the market holds those animals for
//!   the park, so nothing else can take them, until they are adopted or the reservation is
//!   cancelled. A reservation is a hold, not a payment: it costs nothing, cancelling returns the
//!   held animals to stock, and the price is paid once, when the animals arrive. Adopting a
//!   species uses its oldest reservations first, so reserved animals are never charged or taken
//!   from stock twice.
//! - **Rehoming proceeds.** Sending an animal to a partner zoo pays
//!   `rehoming_proceeds_percent` (0–100) of the species' current price, rounded down. At most
//!   the price, so adopting and rehoming the same animal can never make money.
//!
//! Every number is scenario-authored and copied into the park when it is created, so later
//! scenario edits never change a running park; saves persist stock and reservations.
use super::{
    ActionResult, ExpenseCategory, GameState, IncomeCategory, Species, content, content::Catalog,
};
use serde::{Deserialize, Serialize};

/// The most reservations a park can hold at once.
pub(crate) const MAX_RESERVATIONS: usize = 32;

/// One species the market sells: its price and remaining stock, both optional.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Offer {
    pub species: String,
    /// Per animal; `None` charges the species' catalog purchase cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cents: Option<i64>,
    /// Animals the market still has, reserved ones included; `None` is unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<u32>,
}

/// A scenario's optional animal market: offers and rehoming proceeds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MarketDefinition {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    offers: Vec<Offer>,
    #[serde(default)]
    rehoming_proceeds_percent: u32,
}

impl MarketDefinition {
    /// Checks every offer against the catalog: known, distinct species, prices in range.
    pub(crate) fn validate(&self, catalog: &Catalog) -> Result<(), String> {
        if self.rehoming_proceeds_percent > 100 {
            return Err("animal_market/rehoming_proceeds_percent: at most 100".to_owned());
        }
        for (i, offer) in self.offers.iter().enumerate() {
            let at = format!("animal_market/offers/{i}");
            if !catalog
                .species
                .iter()
                .any(|species| species.key == offer.species)
            {
                return Err(format!("{at}: unknown species {}", offer.species));
            }
            if self.offers[..i]
                .iter()
                .any(|other| other.species == offer.species)
            {
                return Err(format!("{at}: duplicate species {}", offer.species));
            }
            if offer
                .price_cents
                .is_some_and(|price| !(0..=content::MAX_CENTS).contains(&price))
            {
                return Err(format!("{at}/price_cents: out of range"));
            }
        }
        Ok(())
    }

    pub(crate) fn market(&self) -> Market {
        Market {
            offers: self.offers.clone(),
            rehoming_proceeds_percent: self.rehoming_proceeds_percent,
            reservations: Vec::new(),
            next_reservation_id: 1,
        }
    }
}

/// Animals of one species held for the park until they arrive or the hold is cancelled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Reservation {
    pub id: u32,
    pub species: String,
    pub count: u32,
}

/// A park's animal market state (saved).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Market {
    offers: Vec<Offer>,
    rehoming_proceeds_percent: u32,
    /// Oldest first.
    reservations: Vec<Reservation>,
    next_reservation_id: u32,
}

impl Market {
    /// The market older parks played under before #110b: catalog prices, unlimited stock, no
    /// rehoming proceeds.
    pub(crate) fn catalog_prices() -> Self {
        MarketDefinition::default().market()
    }

    fn offer(&self, species: &str) -> Option<&Offer> {
        self.offers.iter().find(|offer| offer.species == species)
    }

    /// Animals of `species` reserved for the park.
    pub(crate) fn reserved(&self, species: &str) -> u32 {
        self.reservations
            .iter()
            .filter(|reservation| reservation.species == species)
            .map(|reservation| reservation.count)
            .sum()
    }

    /// Animals of `species` the market can still sell to anyone: stock minus reservations.
    /// `None` is unlimited.
    pub(crate) fn available(&self, species: &str) -> Option<u32> {
        self.offer(species)
            .and_then(|offer| offer.stock)
            .map(|stock| stock.saturating_sub(self.reserved(species)))
    }
}

/// The market as the HUD shows it.
#[derive(Serialize)]
pub(crate) struct MarketView {
    rehoming_proceeds_percent: u32,
    reservations: Vec<ReservationView>,
}

#[derive(Serialize)]
struct ReservationView {
    id: u32,
    species: String,
    label: String,
    count: u32,
    /// What the held animals will cost when they arrive.
    price_cents: i64,
}

impl GameState {
    /// The price of one animal of `species_key` in this park: free without a market.
    pub(crate) fn animal_price(&self, species_key: &str) -> i64 {
        let Some(market) = self.market.as_ref() else {
            return 0;
        };
        market
            .offer(species_key)
            .and_then(|offer| offer.price_cents)
            .or_else(|| {
                self.catalog
                    .species
                    .iter()
                    .find(|species| species.key == species_key)
                    .map(Species::purchase_cost)
            })
            .unwrap_or(0)
    }

    /// Why the market cannot supply `count` animals of `species_key` from the park's
    /// reservations plus free stock, if it cannot. Welcoming parks always can.
    pub(crate) fn market_shortage(&self, species_key: &str, count: u32) -> Option<String> {
        let market = self.market.as_ref()?;
        let reserved = market.reserved(species_key).min(count);
        let available = market.available(species_key)?;
        if available >= count - reserved {
            return None;
        }
        let label = self.species_label(species_key);
        Some(match (available, reserved) {
            (0, 0) => format!("{label} are out of stock"),
            (_, 0) => format!("Only {available} {label} left in stock"),
            _ => format!("{reserved} {label} reserved and only {available} more in stock"),
        })
    }

    fn species_label(&self, species_key: &str) -> String {
        self.catalog
            .species
            .iter()
            .find(|species| species.key == species_key)
            .map_or_else(
                || species_key.to_owned(),
                |species| species.label().to_owned(),
            )
    }

    /// Takes `count` arriving animals of `species_key` out of the market: reservations first,
    /// oldest first, then free stock. The caller has checked supply.
    pub(crate) fn take_from_market(&mut self, species_key: &str, count: u32) {
        let Some(market) = self.market.as_mut() else {
            return;
        };
        let mut from_reservations = market.reserved(species_key).min(count);
        for reservation in &mut market.reservations {
            if from_reservations == 0 {
                break;
            }
            if reservation.species == species_key {
                let used = reservation.count.min(from_reservations);
                reservation.count -= used;
                from_reservations -= used;
            }
        }
        market
            .reservations
            .retain(|reservation| reservation.count > 0);
        if let Some(stock) = market
            .offers
            .iter_mut()
            .find(|offer| offer.species == species_key)
            .and_then(|offer| offer.stock.as_mut())
        {
            *stock = stock.saturating_sub(count);
        }
    }

    /// What rehoming one animal of `species_key` pays: a share of its price in a market park,
    /// nothing in a welcoming one.
    pub(crate) fn rehoming_proceeds(&self, species_key: &str) -> i64 {
        self.market.as_ref().map_or(0, |market| {
            let share = i128::from(self.animal_price(species_key))
                * i128::from(market.rehoming_proceeds_percent)
                / 100;
            i64::try_from(share).expect("a share of a price fits its range")
        })
    }

    /// Pays the rehoming proceeds for one animal of `species_key`, if any. Returns what was paid.
    pub(crate) fn pay_rehoming_proceeds(&mut self, species_key: &str) -> i64 {
        let proceeds = self.rehoming_proceeds(species_key);
        if proceeds > 0 && self.earn(proceeds, IncomeCategory::AnimalRehoming) {
            proceeds
        } else {
            0
        }
    }

    /// Reserves `count` stocked animals of `species_key` for the park (#110b).
    pub(crate) fn reserve_animals(&mut self, species_key: &str, count: u32) -> ActionResult {
        if self.market.is_none() {
            return ActionResult::error(
                "Adoption is immediate in this park; there is nothing to reserve",
            );
        }
        if let Err(message) = self.adoptable_species(species_key) {
            return ActionResult::error(message);
        }
        if !(1..=super::mixed::MAX_ADOPTION_GROUP).contains(&count) {
            return ActionResult::error(format!(
                "Reserve 1 to {} animals at a time",
                super::mixed::MAX_ADOPTION_GROUP
            ));
        }
        let label = self.species_label(species_key);
        let market = self.market.as_mut().expect("checked above");
        let Some(available) = market.available(species_key) else {
            return ActionResult::error(format!(
                "{label} are always in stock; adopt them when a habitat is ready"
            ));
        };
        if available < count {
            return ActionResult::error(if available == 0 {
                format!("{label} are out of stock")
            } else {
                format!("Only {available} {label} left in stock")
            });
        }
        if market.reservations.len() >= MAX_RESERVATIONS {
            return ActionResult::error(format!(
                "At most {MAX_RESERVATIONS} reservations; cancel one first"
            ));
        }
        let id = market.next_reservation_id;
        market.next_reservation_id += 1;
        market.reservations.push(Reservation {
            id,
            species: species_key.to_owned(),
            count,
        });
        self.emit("animals_reserved", Some(id));
        ActionResult::ok(format!(
            "Reserved {count} {label} (reservation #{id}); they are paid for when they arrive"
        ))
    }

    /// Cancels a reservation; its animals return to the market's stock (#110b).
    pub(crate) fn cancel_reservation(&mut self, reservation_id: u32) -> ActionResult {
        let Some(market) = self.market.as_mut() else {
            return ActionResult::error(format!("Reservation #{reservation_id} does not exist"));
        };
        let Some(at) = market
            .reservations
            .iter()
            .position(|reservation| reservation.id == reservation_id)
        else {
            return ActionResult::error(format!("Reservation #{reservation_id} does not exist"));
        };
        let reservation = market.reservations.remove(at);
        let label = self.species_label(&reservation.species);
        self.emit("reservation_cancelled", Some(reservation_id));
        ActionResult::ok(format!(
            "Cancelled reservation #{reservation_id}; {} {label} returned to stock",
            reservation.count
        ))
    }

    pub(crate) fn market_view(&self) -> Option<MarketView> {
        let market = self.market.as_ref()?;
        Some(MarketView {
            rehoming_proceeds_percent: market.rehoming_proceeds_percent,
            reservations: market
                .reservations
                .iter()
                .map(|reservation| ReservationView {
                    id: reservation.id,
                    species: reservation.species.clone(),
                    label: self.species_label(&reservation.species),
                    count: reservation.count,
                    price_cents: self
                        .animal_price(&reservation.species)
                        .saturating_mul(i64::from(reservation.count)),
                })
                .collect(),
        })
    }

    /// Market consistency: known species, prices in range, reservations of positive count
    /// within stock, with allocated, increasing IDs.
    pub(crate) fn market_violation(&self) -> Option<String> {
        let market = self.market.as_ref()?;
        let definition = MarketDefinition {
            offers: market.offers.clone(),
            rehoming_proceeds_percent: market.rehoming_proceeds_percent,
        };
        if let Err(message) = definition.validate(&self.catalog) {
            return Some(message);
        }
        if market.reservations.len() > MAX_RESERVATIONS {
            return Some("too many animal reservations".to_owned());
        }
        let mut previous = 0;
        for reservation in &market.reservations {
            if reservation.id <= previous || reservation.id >= market.next_reservation_id {
                return Some(format!(
                    "reservation {} is out of order or not allocated",
                    reservation.id
                ));
            }
            previous = reservation.id;
            if reservation.count == 0 {
                return Some(format!("reservation {} holds no animals", reservation.id));
            }
            let Some(stock) = market
                .offer(&reservation.species)
                .and_then(|offer| offer.stock)
            else {
                return Some(format!(
                    "reservation {} holds unstocked species {}",
                    reservation.id, reservation.species
                ));
            };
            if market.reserved(&reservation.species) > stock {
                return Some(format!(
                    "reservations of {} exceed its stock",
                    reservation.species
                ));
            }
        }
        None
    }

    /// Charges `cents` for arriving animals; free arrivals record nothing.
    pub(crate) fn pay_for_animals(&mut self, cents: i64) -> Result<(), &'static str> {
        if cents == 0 {
            return Ok(());
        }
        self.spend(cents, ExpenseCategory::AnimalPurchase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Scenario;

    const HABITAT: u32 = 1;

    /// A first-zoo park with a large habitat beside the entrance path and a zoned keeper.
    /// `market` is the scenario's `animal_market`, or `None` for the welcoming default.
    fn park(market: Option<serde_json::Value>) -> GameState {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("../scenarios/first-zoo.json")).unwrap();
        value["id"] = "acquisition-drill".into();
        value["tutorial"] = "none".into();
        value["objectives"] = serde_json::json!([]);
        if let Some(market) = market {
            value["challenge"] = true.into();
            value["animal_market"] = market;
        }
        let mut state = Scenario::parse(&value.to_string())
            .unwrap()
            .create(crate::default_catalog())
            .unwrap();
        let built = state.place_habitat_rect(3, 8, 9, 12);
        assert!(built.ok, "{}", built.message);
        assert!(state.buy_animal_feed().ok);
        state.hire_zoned_keeper();
        state
    }

    fn stocked() -> GameState {
        park(Some(serde_json::json!({
            "offers": [
                { "species": "capybara", "stock": 3 },
                { "species": "flamingo", "price_cents": 5000 }
            ],
            "rehoming_proceeds_percent": 40
        })))
    }

    fn capybara_cost() -> i64 {
        crate::Species::parse("capybara").unwrap().purchase_cost()
    }

    fn first_animal(state: &GameState) -> u32 {
        state.habitats[0].animals[0].id
    }

    fn check(state: &GameState) {
        assert_eq!(state.invariant_violation(), None);
    }

    #[test]
    fn the_welcoming_catalog_is_free_immediate_and_unlimited_but_still_suitable() {
        let mut state = park(None);
        let cash = state.cash_cents;
        let preview = state.evaluate_adoption(HABITAT, "capybara", 3);
        assert!(preview.ok, "{}", preview.message);
        assert_eq!(preview.cost_cents, 0);
        assert!(state.adopt_group(HABITAT, "capybara", 3).ok);
        assert_eq!(state.cash_cents, cash);
        assert_eq!(state.finance_today.animal_purchase_expense_cents, 0);
        assert_eq!(state.habitats[0].animals.len(), 3);
        // Suitability still applies: the habitat has no room for twelve more.
        let crowded = state.evaluate_adoption(HABITAT, "capybara", 12);
        assert!(!crowded.ok);
        assert!(!state.adopt_group(HABITAT, "capybara", 12).ok);
        // Nothing to reserve, and a partner zoo pays nothing.
        assert!(!state.reserve_animals("capybara", 1).ok);
        let rehomed = state.rehome_animal(first_animal(&state));
        assert!(rehomed.ok);
        assert_eq!(state.cash_cents, cash);
        assert_eq!(state.finance_today.animal_rehoming_income_cents, 0);
        assert!(state.market_view().is_none());
        check(&state);
    }

    #[test]
    fn a_market_charges_offer_prices_or_catalog_costs_once_on_arrival() {
        let mut state = stocked();
        let cash = state.cash_cents;
        assert_eq!(state.animal_price("flamingo"), 5000);
        assert_eq!(state.animal_price("capybara"), capybara_cost());
        assert_eq!(
            state.evaluate_adoption(HABITAT, "capybara", 2).cost_cents,
            2 * capybara_cost()
        );
        assert!(state.adopt_group(HABITAT, "capybara", 2).ok);
        assert_eq!(state.cash_cents, cash - 2 * capybara_cost());
        assert_eq!(
            state.finance_today.animal_purchase_expense_cents,
            2 * capybara_cost()
        );
        check(&state);
    }

    #[test]
    fn stock_runs_out_and_rehoming_never_returns_it() {
        let mut state = stocked();
        assert!(state.adopt_group(HABITAT, "capybara", 3).ok);
        let view = state.species_catalog();
        let capybara = view.iter().find(|offer| offer.key == "capybara").unwrap();
        assert_eq!(capybara.stock, Some(0));
        let refused = state.adopt_group(HABITAT, "capybara", 1);
        assert!(!refused.ok);
        assert!(
            refused.message.contains("out of stock"),
            "{}",
            refused.message
        );
        assert!(state.rehome_animal(first_animal(&state)).ok);
        assert_eq!(
            state.market.as_ref().unwrap().available("capybara"),
            Some(0)
        );
        assert!(!state.adopt_group(HABITAT, "capybara", 1).ok);
        // Unstocked offers stay unlimited.
        assert_eq!(state.market.as_ref().unwrap().available("flamingo"), None);
        check(&state);
    }

    #[test]
    fn a_reservation_holds_stock_and_its_animals_are_charged_once() {
        let mut state = stocked();
        let cash = state.cash_cents;
        let reserved = state.reserve_animals("capybara", 2);
        assert!(reserved.ok, "{}", reserved.message);
        // A hold, not a payment.
        assert_eq!(state.cash_cents, cash);
        assert_eq!(
            state.market.as_ref().unwrap().available("capybara"),
            Some(1)
        );
        assert!(!state.reserve_animals("capybara", 2).ok, "only one left");
        // Reserved animals arrive from the hold; only free stock limits the rest.
        let preview = state.evaluate_adoption(HABITAT, "capybara", 3);
        assert!(preview.ok, "{}", preview.message);
        assert_eq!(preview.cost_cents, 3 * capybara_cost());
        assert!(state.adopt_group(HABITAT, "capybara", 3).ok);
        assert_eq!(state.cash_cents, cash - 3 * capybara_cost());
        assert_eq!(
            state.finance_today.animal_purchase_expense_cents,
            3 * capybara_cost()
        );
        let market = state.market.as_ref().unwrap();
        assert!(market.reservations.is_empty(), "the hold is used up");
        assert_eq!(market.available("capybara"), Some(0));
        check(&state);
    }

    #[test]
    fn partly_used_reservations_keep_the_rest_on_hold() {
        let mut state = stocked();
        assert!(state.reserve_animals("capybara", 2).ok);
        assert!(state.adopt_group(HABITAT, "capybara", 1).ok);
        let market = state.market.as_ref().unwrap();
        assert_eq!(market.reserved("capybara"), 1);
        assert_eq!(market.available("capybara"), Some(1));
        // Three more need the one held capybara plus two free ones, and only one is free.
        let blocked = state.evaluate_adoption(HABITAT, "capybara", 3);
        assert!(!blocked.ok);
        assert!(
            blocked
                .message
                .contains("1 Capybara reserved and only 1 more in stock"),
            "{}",
            blocked.message
        );
        check(&state);
    }

    #[test]
    fn reserving_and_cancelling_over_and_over_changes_nothing() {
        let mut state = stocked();
        let (cash, ledger) = (state.cash_cents, state.finance_today);
        for round in 0..5 {
            assert!(state.reserve_animals("capybara", 3).ok);
            assert_eq!(
                state.market.as_ref().unwrap().available("capybara"),
                Some(0)
            );
            let id = state.market.as_ref().unwrap().reservations[0].id;
            assert_eq!(id, round + 1, "reservation IDs are never reused");
            assert!(state.cancel_reservation(id).ok);
            assert!(
                !state.cancel_reservation(id).ok,
                "cancelling twice does nothing"
            );
            check(&state);
        }
        assert_eq!(state.cash_cents, cash);
        assert_eq!(state.finance_today, ledger);
        assert_eq!(
            state.market.as_ref().unwrap().available("capybara"),
            Some(3)
        );
    }

    #[test]
    fn unlimited_species_need_no_reservation() {
        let mut state = stocked();
        let refused = state.reserve_animals("flamingo", 1);
        assert!(!refused.ok);
        assert!(
            refused.message.contains("always in stock"),
            "{}",
            refused.message
        );
        assert!(!state.reserve_animals("capybara", 0).ok);
        assert!(!state.reserve_animals("capybara", 13).ok);
        assert!(!state.reserve_animals("dragon", 1).ok);
    }

    #[test]
    fn adopting_and_rehoming_never_makes_money() {
        let mut state = stocked();
        let cash = state.cash_cents;
        assert!(state.adopt_group(HABITAT, "flamingo", 3).ok);
        let proceeds = 5000 * 40 / 100;
        for paid in 1..=3 {
            let rehomed = state.rehome_animal(first_animal(&state));
            assert!(rehomed.ok);
            assert!(rehomed.message.contains("paid"), "{}", rehomed.message);
            assert_eq!(
                state.finance_today.animal_rehoming_income_cents,
                paid * proceeds
            );
        }
        assert_eq!(state.cash_cents, cash - 3 * 5000 + 3 * proceeds);
        assert!(state.cash_cents < cash);
        // Even at a full refund the cycle only breaks even.
        let mut generous = park(Some(
            serde_json::json!({ "rehoming_proceeds_percent": 100 }),
        ));
        let cash = generous.cash_cents;
        for _ in 0..3 {
            assert!(generous.adopt_group(HABITAT, "capybara", 1).ok);
            assert!(generous.rehome_animal(first_animal(&generous)).ok);
        }
        assert_eq!(generous.cash_cents, cash);
        check(&state);
    }

    #[test]
    fn construction_undo_never_refunds_animals() {
        let mut state = stocked();
        assert!(state.adopt_group(HABITAT, "capybara", 1).ok);
        let (cash, purchases) = (
            state.cash_cents,
            state.finance_today.animal_purchase_expense_cents,
        );
        // The habitat is occupied, so undoing its construction is refused; nothing else moves.
        let undo = state.undo_construction();
        assert!(!undo.ok, "{}", undo.message);
        assert_eq!(state.finance_today.animal_purchase_expense_cents, purchases);
        assert_eq!(state.cash_cents, cash);
        assert_eq!(state.habitats[0].animals.len(), 1);
        assert_eq!(
            state.market.as_ref().unwrap().available("capybara"),
            Some(2)
        );
        check(&state);
    }

    #[test]
    fn stock_and_reservations_survive_save_and_load_and_play_on_identically() {
        let mut state = stocked();
        assert!(state.reserve_animals("capybara", 2).ok);
        assert!(state.adopt_group(HABITAT, "capybara", 1).ok);
        let mut reloaded = crate::save::decode(&crate::save::encode(&state)).unwrap();
        assert_eq!(reloaded.market, state.market);
        for game in [&mut state, &mut reloaded] {
            let adopted = game.adopt_group(HABITAT, "capybara", 2);
            assert!(adopted.ok, "{}", adopted.message);
            assert!(game.rehome_animal(first_animal(game)).ok);
        }
        assert_eq!(reloaded.market, state.market);
        assert_eq!(reloaded.cash_cents, state.cash_cents);
        assert_eq!(reloaded.finance_today, state.finance_today);
    }

    #[test]
    fn markets_are_validated_against_the_catalog() {
        let catalog = crate::default_catalog();
        let parse = |value: serde_json::Value| -> MarketDefinition {
            serde_json::from_value(value).unwrap()
        };
        assert!(parse(serde_json::json!({})).validate(&catalog).is_ok());
        for bad in [
            serde_json::json!({ "rehoming_proceeds_percent": 101 }),
            serde_json::json!({ "offers": [{ "species": "dragon" }] }),
            serde_json::json!({ "offers": [{ "species": "zebra" }, { "species": "zebra" }] }),
            serde_json::json!({ "offers": [{ "species": "zebra", "price_cents": -1 }] }),
        ] {
            assert!(parse(bad.clone()).validate(&catalog).is_err(), "{bad}");
        }
        let mut state = stocked();
        assert!(state.reserve_animals("capybara", 3).ok);
        state.market.as_mut().unwrap().offers[0].stock = Some(2);
        assert!(state.market_violation().is_some(), "holds above stock");
    }

    #[test]
    fn the_recovery_challenge_keeps_its_catalog_prices_explicitly() {
        let scenario = Scenario::built_in("recovery").unwrap();
        let state = scenario.create(crate::default_catalog()).unwrap();
        assert_eq!(state.market, Some(Market::catalog_prices()));
        assert_eq!(state.animal_price("capybara"), capybara_cost());
        for id in ["first-zoo", "partly-prepared", "living-starter"] {
            let state = Scenario::built_in(id)
                .unwrap()
                .create(crate::default_catalog())
                .unwrap();
            assert_eq!(state.market, None, "{id} adopts from the welcoming catalog");
            assert_eq!(state.animal_price("capybara"), 0);
        }
    }
}
