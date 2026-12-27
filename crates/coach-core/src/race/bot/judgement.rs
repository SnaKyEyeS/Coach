//! How bots ride, in numbers: one table, and all of it is judgement.
//!
//! None of these was measured on anybody. They were chosen and tuned with `examples/races`
//! until the races came out as real ones do. What differs from one kind of bot to another is
//! in [`style`](crate::race::style), and what follows from physics is in
//! [`company`](super::company) and not here.

use core::time::Duration;

use crate::race::curve::Curve;

// The reserve, from 0 to 1.

/// With less left than this a bot spares itself: in the wind, on a wheel, and for attacks.
pub(super) const TIRED: f64 = 0.40;
/// The rest is for the finish: with less it lets a wheel go rather than spend any.
pub(super) const EMPTY: f64 = 0.20;
/// It attacks of its own accord only with more than this.
pub(super) const FRESH: f64 = 0.7;

// Power, as a multiple of FTP or of what can be held up to the finish.

/// How fast it rises in every second: a sprint takes some two seconds to get going, as it does
/// a person.
pub(super) const RISING: f64 = 1.5;
/// The most for the wheel of one who attacks.
pub(super) const ANSWERING: f64 = 2.2;
/// The most for passing the others to the front.
pub(super) const NO_HURRY: f64 = 1.35;
/// After the finish.
pub(super) const ROLLING_OUT: f64 = 0.5;
/// The tempo of a bunch at the start of a race, where everybody leaves the work to the others.
/// It rises to 1 at the end.
pub(super) const CALM: f64 = 0.86;
/// The first tempo of all, from which it rises to the usual in the first [`START_S`].
pub(super) const EASY_START: f64 = 0.75;
/// What is added in the wind by those who share the work, by how many they are: with it they
/// are about as fast as their mean shelter allows.
pub(super) const SHARED: Curve = &[(1.0, 0.0), (2.0, 0.06), (3.0, 0.17), (5.0, 0.32)];
/// How willingly a group shares the work without a reason, by its size: the more there are,
/// the less does anybody think that it is up to him.
pub(super) const WORKING: Curve = &[(6.0, 1.0), (11.0, 0.0)];
/// How willingly a bunch does when somebody has to be caught, or kept away.
pub(super) const CHASING: f64 = 0.6;
/// The tempo while closing a gap to others, and while waiting for others.
pub(super) const CLOSING: f64 = 1.2;
pub(super) const WAITING: f64 = 0.85;

// Times, in seconds.

/// The start: nobody attacks, and everybody is slow. After a neutral roll-out it begins at the flag,
/// with everybody on the move: at the pace of the car, which is easy, and less than what most of them
/// would do by themselves. The first tempo, [`EASY_START`] of a [`CALM`] one, is about what the first
/// behind the car have given: the race begins without a jump.
pub(super) const START_S: f64 = 60.0;
/// A turn in the wind, for one who does no work and for one who does all of it, and between
/// which multiples of that it may be. No two are alike.
pub(super) const TURN_S: (f64, f64) = (6.0, 45.0);
pub(super) const TURNS_VARY: (f64, f64) = (0.3, 1.7);
/// Who has led for longer is relieved: the person on the trainer cannot fall back by himself.
pub(super) const LONGEST_LEAD: f64 = 60.0;
/// For so long after taking the front one looks after those behind.
pub(super) const TAKING_OVER: f64 = 20.0;
/// An answer to an attack is given up after this, and who was let go is forgotten after that.
pub(super) const LONGEST_ANSWER: f64 = 45.0;
pub(super) const LET_GO_FOR: f64 = 60.0;
/// It takes long to believe that one is stronger than the others, and little to see that one
/// is not.
pub(super) const COMPARED_OVER: (f64, f64) = (400.0, 20.0);
/// Before the line: from here on a stronger one may try it alone, and one who is alone gives
/// all he has.
pub(super) const ALL_OUT: Duration = Duration::from_secs(240);
/// From here on nobody wants to be in front any more, and it is too late to try it alone.
pub(super) const LAST_TURNS: f64 = 75.0;
/// From here on nobody spares himself.
pub(super) const FINALE: Duration = Duration::from_secs(40);

// How likely something is, in every second.

/// Giving up the front in the last [`LAST_TURNS`].
pub(super) const LETS_OTHERS_LEAD: f64 = 0.15;
/// Trying it alone late, for each 1 of strength above [`AS_STRONG`].
pub(super) const GOING_LATE: f64 = 0.5;
/// Up to this strength one thinks that one is as strong as the others.
pub(super) const AS_STRONG: f64 = 0.05;

// Places on the road, in metres, and speeds, in m/s.

/// How far away a wheel may be that is ridden up to: for a fresh bot, and for a tired one.
pub(super) const REACH: (f64, f64) = (15.0, 3.0);
/// An attack is answered up to this gap.
pub(super) const ANSWERED_WITHIN: f64 = 25.0;
/// How far from the middle one rides who falls back beside a bunch.
pub(in crate::race) const BESIDE_THE_BUNCH: f64 = 1.6;
/// How much slower than the bunch he is. A little: he has to get up to its speed again.
pub(super) const FALLING_BACK: f64 = 0.6;
/// Whoever goes with less than this share of one's own speed in the wind, and does not get
/// faster, is no wheel but in the way. The best shelter saves a third of the power, which is
/// worth an eighth of the speed, so one is better off alone long before; the rest is patience
/// with one who eases off for a moment. On a level road he may freewheel for six
/// seconds or more.
pub(in crate::race) const TOO_SLOW: f64 = 0.80;
/// How much faster than the bunch one is who comes to its front.
pub(super) const COMING_THROUGH: f64 = 1.0;
/// How far behind the foremost one rides who works beside him.
pub(super) const HALF_A_WHEEL: f64 = 0.3;
/// Who has just taken the front slows down for the next one behind when he is further away
/// than this, by so many m/s for every metre.
pub(super) const EASY_GAP: f64 = 1.2;
pub(super) const LOOKING_AFTER: f64 = 0.2;

// What a bot takes for granted.

/// The shelter that somebody at the front is thought to have.
pub(super) const AT_THE_FRONT: f64 = 0.05;
/// Who goes with less than this share of one's own power tells nothing about his strength.
pub(super) const MOST_EASY: f64 = 0.7;
