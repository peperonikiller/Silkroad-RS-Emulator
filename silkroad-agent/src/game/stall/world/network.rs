//! Search over all open stalls, and purchases from a distance.
use super::*;
use crate::game::consignment::catalog;
use silkroad_protocol::stall_network::*;

/// The client blocks its search button for ten seconds (00CB5573). Half a
/// second is left for the way of the request.
const SEARCH_DELAY: Duration = Duration::from_millis(9_500);
/// Local choice for turning pages. A quicker request waits.
const PAGE_DELAY: Duration = Duration::from_millis(200);
/// Local choice: no purchase so soon after a new page. The client may have
/// sent it before the page arrived.
const CROSSING: Duration = Duration::from_millis(500);
const ANOTHER_PAGE: u8 = 3;

/// The searches of one player.
#[derive(Default)]
pub(in crate::game::stall) struct Searches {
    /// The last search that was not only another page.
    searched: Option<Duration>,
    /// The last page that was sent.
    answered: Option<Duration>,
    /// The request that waits for `answer_waiting`. The client asks for one
    /// page at a time.
    waiting: Option<StallNetworkSearch>,
}

impl Stalls {
    /// B461 clears the selected row (00CB12F0), and B463 needs that row to put
    /// the item into the bag (00CB0FC0). So no page is sent during a purchase.
    /// A refusal would not do: only a page ends the wait that keeps the client
    /// from turning pages (00CB33DC, 00CB5FA0).
    pub(super) fn search(&mut self, player: Entity, request: &StallNetworkSearch, now: Duration, live: &Live) {
        let buying = self.owners.values().any(|stall| stall.selling_to == Some(player));
        let searches = self.searches.entry(player).or_default();
        let early = request.kind == ANOTHER_PAGE && within(searches.answered, PAGE_DELAY, now);
        if buying || early {
            searches.waiting = Some(*request);
            return;
        }
        let response = match searches.allow(player, request.kind, now, live) {
            Ok(()) => StallNetworkSearchResponse::Success { page: self.page(request, live) },
            Err(code) => StallNetworkSearchResponse::Failure { code },
        };
        live.send(player, response);
    }

    /// Requests that still have to wait are put back.
    pub(super) fn answer_waiting(&mut self, now: Duration, live: &Live) {
        let waiting: Vec<_> = self
            .searches
            .iter_mut()
            .filter_map(|(&player, searches)| Some((player, searches.waiting.take()?)))
            .collect();
        for (player, request) in waiting {
            self.search(player, &request, now, live);
        }
    }

    pub(super) fn end_search(&mut self, player: Entity) {
        if let Some(searches) = self.searches.get_mut(&player) {
            searches.waiting = None;
        }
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
        if within(self.searches.get(&buyer).and_then(|searches| searches.answered), CROSSING, now) {
            return Err(error::BUSY);
        }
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

impl Searches {
    /// Turning a page does not start the ten seconds again, but it needs a
    /// search first.
    fn allow(&mut self, player: Entity, kind: u8, now: Duration, live: &Live) -> Result<(), u16> {
        in_town(player, live)?;
        if kind == ANOTHER_PAGE {
            self.searched.ok_or(error::BUSY)?;
        } else if within(self.searched, SEARCH_DELAY, now) {
            return Err(error::BUSY);
        } else {
            self.searched = Some(now);
        }
        self.answered = Some(now);
        Ok(())
    }
}

fn within(last: Option<Duration>, delay: Duration, now: Duration) -> bool {
    last.is_some_and(|last| now < last + delay)
}

fn in_town(player: Entity, live: &Live) -> Result<(), u16> {
    let peer = live.present(player).ok_or(error::BUSY)?;
    if is_town(peer.position.location().region()) { Ok(()) } else { Err(NOT_IN_TOWN) }
}

/// The client heads this column "Level".
fn level(good: &Good) -> u8 {
    good.item.reference.required_level.map_or(0, |level| level.get())
}
