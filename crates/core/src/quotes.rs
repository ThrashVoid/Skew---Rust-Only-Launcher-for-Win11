//! A sentence for every day. All of them are old enough to belong to everybody.
use crate::date::Date;

/// What was said, and by whom.
pub const ALL: [(&str, &str); 29] = [
    ("We suffer more often in imagination than in reality.", "Seneca"),
    ("The universe is transformation: life is opinion.", "Marcus Aurelius"),
    ("Our life is frittered away by detail.", "Henry David Thoreau"),
    ("Hitch your wagon to a star.", "Ralph Waldo Emerson"),
    ("Nothing great was ever achieved without enthusiasm.", "Ralph Waldo Emerson"),
    ("What’s past is prologue.", "William Shakespeare"),
    ("Brevity is the soul of wit.", "William Shakespeare"),
    ("Though she be but little, she is fierce.", "William Shakespeare"),
    ("Forever is composed of nows.", "Emily Dickinson"),
    ("I dwell in Possibility.", "Emily Dickinson"),
    ("I am large, I contain multitudes.", "Walt Whitman"),
    ("Great works are performed not by strength, but by perseverance.", "Samuel Johnson"),
    ("What is now proved was once only imagined.", "William Blake"),
    ("We are all in the gutter, but some of us are looking at the stars.", "Oscar Wilde"),
    ("A man who dares to waste one hour of time has not discovered the value of life.", "Charles Darwin"),
    ("If I have seen further it is by standing on the shoulders of giants.", "Isaac Newton"),
    ("There is no charm equal to tenderness of heart.", "Jane Austen"),
    ("I am no bird; and no net ensnares me.", "Charlotte Brontë"),
    ("What do we live for, if it is not to make life less difficult to each other?", "George Eliot"),
    ("I am not afraid of storms, for I am learning how to sail my ship.", "Louisa May Alcott"),
    ("Nothing contributes so much to tranquillize the mind as a steady purpose.", "Mary Shelley"),
    ("The mind is its own place.", "John Milton"),
    ("To strive, to seek, to find, and not to yield.", "Alfred Tennyson"),
    ("Lost time is never found again.", "Benjamin Franklin"),
    ("Chance favours only the prepared mind.", "Louis Pasteur"),
    ("If there is no struggle, there is no progress.", "Frederick Douglass"),
    ("A thing of beauty is a joy for ever.", "John Keats"),
    ("There is nothing in the world so irresistibly contagious as laughter and good humour.", "Charles Dickens"),
    ("A man’s reach should exceed his grasp.", "Robert Browning"),
];
/// The one for a day, or one of those after it. They go round in an order that does not put the same name twice in a row.
pub fn of(day: Date, another: usize) -> (&'static str, &'static str) {
    const STEP: i64 = 11;
    let i = (day.days() + another as i64) * STEP;
    ALL[i.rem_euclid(ALL.len() as i64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_of_them_come_up_and_no_name_twice_in_a_row() {
        let day = Date::new(2026, 12, 28);
        let v: Vec<_> = (0..ALL.len()).map(|i| of(day, i)).collect();
        assert!(ALL.iter().all(|q| v.contains(q)));
        assert!(v.windows(2).all(|w| w[0].1 != w[1].1));
        assert_eq!(of(day, 1), of(day.add(1), 0));
    }
}
