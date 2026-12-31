// Optional browser-test dependency.
import {isAbsolute} from 'node:path';
import {pathToFileURL} from 'node:url';
const specifier = process.env.CG_PLAYWRIGHT_MODULE ?? "playwright-core";
const browserModule = await import(isAbsolute(specifier) ? pathToFileURL(specifier).href : specifier);
export const chromium = browserModule.chromium;
