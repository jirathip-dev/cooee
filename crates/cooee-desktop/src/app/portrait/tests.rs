use super::{Lane, Portrait};

#[test]
fn land_only_on_new_success() {
    let mut p = Portrait::default();
    p.observe(Lane::Done, Some(4));
    assert!(!p.landed());
    for state in [Lane::Idle, Lane::Fail, Lane::Needs] {
        p.observe(Lane::Working, Some(4));
        p.observe(state, Some(5));
        assert!(!p.landed());
    }
    p.observe(Lane::Working, Some(5));
    p.stop();
    p.observe(Lane::Working, Some(6));
    p.observe(Lane::Done, Some(6));
    assert!(!p.landed());
    p.observe(Lane::Working, Some(6));
    p.observe(Lane::Done, Some(7));
    assert!(p.landed());
}
