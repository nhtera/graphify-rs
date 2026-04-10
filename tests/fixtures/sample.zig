const std = @import("std");

// NOTE: 2D point with distance calculation
const Point = struct {
    x: f64,
    y: f64,

    pub fn distance(self: Point, other: Point) f64 {
        const dx = self.x - other.x;
        const dy = self.y - other.y;
        return std.math.sqrt(dx * dx + dy * dy);
    }
};

const Color = enum {
    red,
    green,
    blue,
};

pub fn add(a: i32, b: i32) i32 {
    return a + b;
}

pub fn multiply(a: i32, b: i32) i32 {
    return a * b;
}

pub fn main() void {
    const result = add(1, 2);
    _ = multiply(result, 3);
}
