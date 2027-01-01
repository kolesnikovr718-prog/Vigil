//! Прямоугольник окна в настоящих точках экрана: по нему вкладку ставят туда, где её отпустили.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
