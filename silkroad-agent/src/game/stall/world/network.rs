//! Search over all open stalls, and purchases from a distance.
use super::*;
use crate::game::consignment::catalog;
use silkroad_protocol::stall_network::*;

/// The client blocks its search button for ten seconds (00CB5573). Half a
/// second is left for the way of the request.
const SEARCH_DELAY: Duration = Duration::from_millis(9_500);
/// Local choice for turning pages, which the client does not limit.
const PAGE_DELAY: Duration = Duration::from_millis(200);
const ANOTHER_PAGE: u8 = 3;

impl Stalls {
    pub(super) fn search(&mut self, player: Entity, request: &StallNetworkSearch, now: Duration, live: &Live) {
        let response = match self.allow_search(player, request.kind, now, live) {
            Ok(()) => StallNetworkSearchResponse::Success { page: self.page(request, live) },
            Err(code) => StallNetworkSearchResponse::Failure { code },
        };
        live.send(player, response);
    }

    fn allow_search(&mut self, player: Entity, kind: u8, now: Duration, live: &Live) -> Result<(), u16> {
        in_town(player, live)?;
        let last = self.searches.get(&player).copied();
        let delay = if kind == ANOTHER_PAGE { PAGE_DELAY } else { SEARCH_DELAY };
        // Turning a page does not start the ten seconds again, but it needs a
        // search first.
        match last {
            Some((searched, turned)) if kind == ANOTHER_PAGE => {
                if now < turned.max(searched) + delay {
                    return Err(error::BUSY);
                }
                self.searches.insert(player, (searched, now));
            },
            None if kind == ANOTHER_PAGE => return Err(error::BUSY),
            Some((searched, _)) if now < searched + delay => return Err(error::BUSY),
            _ => {
                self.searches.insert(player, (now, Duration::ZERO));
            },
        }
        Ok(())
    }

    /// The cheapest offers first. Pages follow the present state, so a row
    /// may move between two requests. A purchase checks it again.
    fn page(&self, request: &StallNetworkSearch, live: &Live) -> StallNetworkPage {
        let mut found: Vec<_> = self
            .owners
            .iter()
            .flat_map(|(&owner, stall)| stall.listed().map(move |(slot, good)| (owner, stall.uid, slot, good)))
            .filter(|(.., good)| {
                catalog::category(good.item.reference) == Some(request.category)
                    && (request.degree == 0 || catalog::degree(good.item.reference) == request.degree)
            })
            .collect();
        found.sort_unstable_by_key(|(.., good)| (good.price, good.offer));
        let pages = found.len().div_ceil(ROWS_PER_PAGE).min(usize::from(u8::MAX)) as u8;
        let rows = found
            .into_iter()
            .skip(usize::from(request.page) * ROWS_PER_PAGE)
            .take(if request.page < pages { ROWS_PER_PAGE } else { 0 })
            .map(|(owner, uid, slot, good)| StallNetworkRow {
                rent: crate::game::devil::rent(&good.item),
                content: build_item_content_data(&good.item),
                owner: uid,
                seller: live.shown_name(owner).unwrap_or_default(),
                slot,
                amount: good.amount,
                level: level(good),
                price: good.price,
                offer: good.offer,
            })
            .collect();
        StallNetworkPage { pages, rows }
    }

    /// The buyer pays the price they saw for the offer they saw, or nothing.
    pub(super) fn buy_remote(
        &mut self,
        buyer: Entity,
        request: &StallNetworkBuy,
        now: Duration,
        live: &mut Live,
        store: &mut Store,
    ) -> Result<(), u16> {
        in_town(buyer, live)?;
        let (owner, stall) = self
            .owners
            .iter()
            .find(|(_, stall)| stall.uid == request.owner)
            .map(|(&owner, stall)| (owner, stall))
            .ok_or(error::MARKET_CLOSED)?;
        let good = stall.for_sale(request.slot, now)?;
        let seen = (request.offer, request.price, request.amount, request.level);
        if seen != (good.offer, good.price, good.amount, level(&good)) {
            return Err(error::NOTHING_TO_SELL);
        }
        self.settle([owner, buyer], request.slot, &good, true, live, store)
    }
}

fn in_town(player: Entity, live: &Live) -> Result<(), u16> {
    let peer = live.present(player).ok_or(error::BUSY)?;
    if is_town(peer.position.location().region()) { Ok(()) } else { Err(NOT_IN_TOWN) }
}

/// The client heads this column "Level".
fn level(good: &Good) -> u8 {
    good.item.reference.required_level.map_or(0, |level| level.get())
}
