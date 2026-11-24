// jsdom ships no types and @types/jsdom is not a dependency: this declares only what the tests use.
declare module 'jsdom' {
  export class ResourceLoader {
    fetch(url: string): Promise<Buffer> | null
  }
  export class JSDOM {
    constructor(html?: string, options?: { url?: string; pretendToBeVisual?: boolean; resources?: ResourceLoader })
    readonly window: Window & typeof globalThis
  }
}
