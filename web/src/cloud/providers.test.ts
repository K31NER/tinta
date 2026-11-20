// Proveedores de la nube: lista, campos y credenciales que se mandan a la API.
import { test } from "node:test";
import assert from "node:assert/strict";
import { PROVIDERS, credsFrom, providerById } from "./providers.ts";

const p = (id: string) => providerById(id)!;

test("hay_ocho_proveedores_con_logo_y_ayuda", () => {
  assert.deepEqual(PROVIDERS.map((x) => x.id), ["b2", "r2", "s3", "wasabi", "koofr", "nextcloud", "s3-otro", "webdav-otro"]);
  for (const x of PROVIDERS) {
    assert.equal(typeof x.logo, "function", x.id);
    assert.ok(x.name && x.tag, x.id);
    assert.ok(x.fields.length >= 2, x.id);
    // «Otro S3/WebDAV» no tienen una página de claves propia.
    if (x.id.endsWith("-otro")) assert.equal(x.help, "");
    else assert.match(x.help, /^https:\/\//, x.id);
  }
});

test("credsFrom_b2_arma_el_endpoint_con_la_region", () => {
  const c = credsFrom(p("b2"), { region: "us-west-004", bucket: "tinta", access_key: "004abc", secret_key: "K004secreto" });
  assert.deepEqual(c, {
    kind: "s3", endpoint: "https://s3.us-west-004.backblazeb2.com", region: "us-west-004", bucket: "tinta", access_key: "004abc", secret_key: "K004secreto",
  });
});

test("credsFrom_r2_arma_el_endpoint", () => {
  const c = credsFrom(p("r2"), { account: "abc", bucket: "b", access_key: "ak", secret_key: "sk" });
  assert.deepEqual(c, { kind: "s3", endpoint: "https://abc.r2.cloudflarestorage.com", region: "auto", bucket: "b", access_key: "ak", secret_key: "sk" });
});

test("credsFrom_s3_y_wasabi_usan_su_plantilla", () => {
  const v = { region: "eu-west-1", bucket: "b", access_key: "ak", secret_key: "sk" };
  assert.equal((credsFrom(p("s3"), v) as { endpoint: string }).endpoint, "https://s3.eu-west-1.amazonaws.com");
  assert.equal((credsFrom(p("wasabi"), v) as { endpoint: string }).endpoint, "https://s3.eu-west-1.wasabisys.com");
});

test("credsFrom_otro_s3_usa_la_url_entera_y_region_por_defecto", () => {
  const c = credsFrom(p("s3-otro"), { endpoint: "http://127.0.0.1:9000/", region: "", bucket: "b", access_key: "ak", secret_key: "sk" });
  assert.deepEqual(c, { kind: "s3", endpoint: "http://127.0.0.1:9000", region: "us-east-1", bucket: "b", access_key: "ak", secret_key: "sk" });
});

test("credsFrom_nextcloud_arma_la_url", () => {
  const c = credsFrom(p("nextcloud"), { server: "nube.ejemplo.org", user: "ana", password: "pw" });
  assert.deepEqual(c, { kind: "webdav", url: "https://nube.ejemplo.org/remote.php/dav/files/ana/", user: "ana", password: "pw" });
  // Con el esquema y una barra final, igual.
  const d = credsFrom(p("nextcloud"), { server: "https://nube.ejemplo.org/", user: "ana", password: "pw" });
  assert.equal((d as { url: string }).url, "https://nube.ejemplo.org/remote.php/dav/files/ana/");
});

test("credsFrom_koofr_tiene_la_url_fija", () => {
  const c = credsFrom(p("koofr"), { user: "ana@ejemplo.org", password: "pw" });
  assert.deepEqual(c, { kind: "webdav", url: "https://app.koofr.net/dav/Koofr/", user: "ana@ejemplo.org", password: "pw" });
});

test("credsFrom_otro_webdav_usa_la_url_entera", () => {
  const c = credsFrom(p("webdav-otro"), { url: " https://dav.ejemplo.org/tinta/ ", user: "u", password: "pw" });
  assert.deepEqual(c, { kind: "webdav", url: "https://dav.ejemplo.org/tinta/", user: "u", password: "pw" });
});

test("credsFrom_recorta_espacios", () => {
  const c = credsFrom(p("r2"), { account: "  abc ", bucket: " b\n", access_key: "\tak ", secret_key: " sk  " });
  assert.deepEqual(c, { kind: "s3", endpoint: "https://abc.r2.cloudflarestorage.com", region: "auto", bucket: "b", access_key: "ak", secret_key: "sk" });
});
