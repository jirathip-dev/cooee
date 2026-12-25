use cooee_ffi::models::Seated;
use gpui::Pixels;

pub(super) const LINE: f32 = 59.;

pub(super) struct SeatOrder {
    pub(super) thread: String,
    pub(super) seats: Vec<Seated>,
    pub(super) bot: String,
    pub(super) offset: f32,
    start: usize,
    from: Pixels,
    moved: f32,
    held: bool,
}

impl SeatOrder {
    pub(super) fn new(thread: &str, seats: &[Seated], bot: &str, from: Pixels) -> Option<Self> {
        Some(Self {
            thread: thread.to_owned(),
            seats: seats.to_vec(),
            bot: bot.to_owned(),
            offset: 0.,
            start: seats.iter().position(|s| s.id == bot)?,
            from,
            moved: 0.,
            held: true,
        })
    }

    pub(super) const fn held(&self) -> bool {
        self.held
    }

    fn at(&self) -> Option<usize> {
        self.seats.iter().position(|s| s.id == self.bot)
    }

    pub(super) fn drag(&mut self, y: Pixels) {
        let Some(mut at) = self.at() else { return };
        let travel = f32::from(y - self.from);
        while travel - self.moved > LINE / 2. && at + 1 < self.seats.len() {
            self.seats.swap(at, at + 1);
            at += 1;
            self.moved += LINE;
        }
        while travel - self.moved < -LINE / 2. && at > 0 {
            self.seats.swap(at, at - 1);
            at -= 1;
            self.moved -= LINE;
        }
        self.offset = travel - self.moved;
    }

    pub(super) fn drop(&mut self) -> Option<usize> {
        self.held = false;
        self.offset = 0.;
        self.at().filter(|at| *at != self.start)
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::super::mention::tests::seat;
    use super::*;

    fn order(bot: &str) -> SeatOrder {
        let seats = ["a", "b", "c"].map(|id| seat(id, id));
        SeatOrder::new("t", &seats, bot, px(100.)).unwrap()
    }

    fn ids(order: &SeatOrder) -> String {
        order.seats.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn the_others_make_room_once_the_bot_is_half_over_them() {
        let mut order = order("a");
        order.drag(px(100. + LINE * 0.4));
        assert_eq!((ids(&order), order.offset > 0.), ("abc".into(), true));
        order.drag(px(100. + LINE * 0.6));
        assert_eq!((ids(&order), order.offset < 0.), ("bac".into(), true));
        order.drag(px(900.));
        assert_eq!(ids(&order), "bca");
        assert_eq!(order.drop(), Some(2));
        assert!(!order.held() && order.offset == 0.);
    }

    #[test]
    fn letting_go_where_it_was_changes_nothing() {
        let mut order = order("b");
        order.drag(px(0.));
        assert_eq!(ids(&order), "bac");
        order.drag(px(100.));
        assert_eq!((ids(&order), order.drop()), ("abc".into(), None));
        assert!(SeatOrder::new("t", &[], "b", px(0.)).is_none());
    }
}
