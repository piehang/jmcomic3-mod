export function buildTokenparam(ts: number): string;
export function buildToken(ts: number): string;
export function sliceCount(aid: number, pageStem: string): number;
export function needsUnscramble(imageUrl: string, aid: number, scrambleId: number): boolean;
export function extractPageStem(imageUrl: string, fallbackPage: string): string;
export function computeStripPlanJson(imgHeight: number, numSlices: number): string;
export function decryptHostPayloadText(ciphertextB64: string): string;
