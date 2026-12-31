/* tslint:disable */
/* eslint-disable */
/**
 * A name as a page writes it, and the words the page sets beside it for what the person did.
 */
export interface PageCredit {
    name: string;
    role?: string;
    /**
     * Whether the page turns names around, as `Thomas,David` or `雅章, 村上`.
     */
    inverted?: boolean;
}

/**
 * The title and display label after reconciling the page's independent edition statements.
 */
export interface PageEdition {
    title: string;
    label?: string;
}


/**
 * [`page_authors`] for a runtime.
 *
 * # Errors
 * Throws when a value is no `PageCredit`.
 */
export function pageAuthors(credits: PageCredit[]): string[];

/**
 * [`page_edition`] for a runtime.
 *
 * # Errors
 * Throws when the result cannot be passed back to JavaScript.
 */
export function pageEdition(title: string, statements: string[], material: string[]): PageEdition | undefined;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly pageAuthors: (a: number, b: number) => [number, number, number, number];
    readonly pageEdition: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_alloc: () => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
