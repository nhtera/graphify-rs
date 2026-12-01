import { double, triple } from "./lib";

export function compute(n: number): number {
  return double(n) + triple(n);
}

export function entry(): number {
  return compute(3);
}
