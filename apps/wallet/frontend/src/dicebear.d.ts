// The wallet's vendored DiceBear runtime ships as plain ES modules.
declare module '*/ui/vendor/dicebear/index.js' {
  export class Style {
    constructor(definition: object);
  }
  export class Avatar {
    constructor(style: Style, options: { seed: string; textureProbability?: number });
    toString(): string;
    toDataUri(): string;
  }
}

declare module '*/ui/vendor/identicon.js' {
  const definition: object;
  export default definition;
}

declare module '*/ui/vendor/bottts-neutral.js' {
  const definition: object;
  export default definition;
}
