//! card.resource: the PCMCIA slot of the A600 and A1200.

use amiga_sys::types as t;
use amiga_sys::Card;

pub fn check() -> crate::Check {
    let Ok(card) = Card::open() else {
        println!("ndk: cardres skipped");
        return Ok(());
    };
    ensure!(card.CardInterface() == t::CARD_INTERFACE_AMIGA_0);
    // No one inserts or removes a card during the check.
    let changes = card.CardChangeCount();
    let status = card.ReadCardStatus();
    ensure!(card.ReadCardStatus() == status && card.CardChangeCount() == changes);
    let map = card.GetCardMap().ok_or("GetCardMap returned NULL")?;
    ensure!(card.GetCardMap() == Some(map));
    // SAFETY: the map is the resource's own and is only read.
    let common = unsafe { (*map.as_ptr()).cmm_CommonMemory };
    println!("ndk: cardres status {status:#x} changes {changes} common memory {common:p}");
    Ok(())
}
