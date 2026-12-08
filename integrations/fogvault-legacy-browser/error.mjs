import catalog from './errors.js';

// Catalog code of each detail listed under exactly one code.
const listed=new Map();
for(const [code,{details}] of Object.entries(catalog.errors))for(const detail of details)listed.set(detail,listed.has(detail)?undefined:code);
const adapterCodes={resource_limit:'vault.full'};

/** Catalog error. A catalog `code` from a wrapped failure is kept. */
export class LegacyImportError extends Error {
 constructor(detail,code){
  code=catalog.errors[code]?code:adapterCodes[detail]??listed.get(detail)??'internal.unexpected';
  const {action,message}=catalog.errors[code];
  super(message);this.name='LegacyImportError';this.code=code;this.detail=detail;this.action=action;
 }
}
