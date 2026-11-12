// Shared types for the JSDoc checks (Wave 0 spec 03, section 5.2). Not shipped: types/ is outside the packaged folders.
// Coordinates: a position is a 0-based index; a range is half-open { from, to }; see app/js/core/dna.js.

declare namespace CloneBioTypes {
  /** Half-open range of 0-based positions. On a circular sequence from > to runs over the origin. */
  interface Range { from: number; to: number }
  /** One part of a feature location. strand is 1, -1 or 0. */
  interface Part { from: number; to: number; strand?: number }
  interface Feature {
    type: string;
    name?: string;
    from?: number;
    to?: number;
    strand?: number;
    parts?: Part[];
    qualifiers?: Record<string, string | string[]>;
    color?: string;
    [k: string]: any;
  }
  /** A sequence document as the readers produce it. */
  interface Doc {
    name?: string;
    seq: string;
    circular?: boolean;
    features: Feature[];
    [k: string]: any;
  }
  /** A catalogue enzyme: recognition site, top and bottom strand cut offsets. */
  interface Enzyme { name: string; site: string; top: number; bottom: number; suppliers?: string; [k: string]: any }
  interface Cut { pos: number; enzyme: string }
  interface Fragment { from: number; to: number; length: number; [k: string]: any }
  /** The object a UMD module is attached to: self in the renderer, never read in Node. */
  type Root = typeof globalThis & { CloneBio?: Record<string, any>; CloneBioData?: Record<string, any> };
}

interface Window {
  CloneBio?: Record<string, any>;
  CloneBioData?: Record<string, any>;
}
