// Proveedores de la nube: campos que se piden, plantilla de endpoint/URL y logo.
//
// Logos de Backblaze, Cloudflare, Wasabi y Nextcloud: Simple Icons 16.38.0
// (https://simpleicons.org, CC0 1.0). Amazon S3: Simple Icons 9.21.0 (CC0 1.0; las
// versiones nuevas ya no lo traen). Koofr no está en Simple Icons: su icono aquí es uno
// neutro propio. Las marcas son de sus dueños; el logo solo identifica el servicio.
// El color de marca va como `fill` del propio SVG (es contenido, no tema).
import { icons } from "../icons.ts";

export type ProviderId = "b2" | "r2" | "s3" | "wasabi" | "s3-otro" | "koofr" | "nextcloud" | "webdav-otro";

export interface Field {
  key: string;
  label: string;
  placeholder?: string;
  /** Línea de ayuda bajo el campo. */
  hint?: string;
  secret?: boolean;
  /** Puede quedar vacío. */
  optional?: boolean;
}

export interface Provider {
  id: ProviderId;
  name: string;
  kind: "s3" | "webdav";
  /** «10 GB gratis», «de pago», «tu servidor», «MinIO…», «URL propia». */
  tag: string;
  /** Página de «¿Dónde consigo las claves?» (vacía en «Otro S3/WebDAV»). */
  help: string;
  fields: Field[];
  logo: () => SVGElement;
}

export type S3Creds = { kind: "s3"; endpoint: string; region: string; bucket: string; access_key: string; secret_key: string };
export type WebDavCreds = { kind: "webdav"; url: string; user: string; password: string };

/** Logo de 24×24 con un solo trazado en el color de la marca. */
const brand = (hex: string, d: string) => (): SVGElement => {
  const t = document.createElement("template");
  t.innerHTML = `<svg class="cloud-logo" viewBox="0 0 24 24" aria-hidden="true"><path fill="#${hex}" d="${d}"/></svg>`;
  return t.content.firstElementChild as SVGElement;
};
/** Icono propio en el color del texto (sin marca). */
const plain = (make: () => SVGElement) => (): SVGElement => {
  const e = make();
  e.setAttribute("class", "cloud-logo plain");
  return e;
};

/** Koofr no está en Simple Icons: marca neutra propia (una «K» en un recuadro). */
const koofrMark = (): SVGElement => {
  const t = document.createElement("template");
  t.innerHTML = `<svg class="cloud-logo plain" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="3.5" width="17" height="17" rx="5"/><path d="M9.5 8v8M15 8l-4 4 4 4"/></svg>`;
  return t.content.firstElementChild as SVGElement;
};

const BACKBLAZE = "M9.3108.0003c.6527 1.3502 1.5666 4.0812-1.3887 7.1738-1.8096 1.8796-3.078 3.8487-2.3496 6.0644.3642 1.1037 1.1864 2.5079 2.8867 2.7852.6107.1008 1.3425-.0006 1.7403-.1406 2.4538-.8544 2.098-3.4138 1.5546-5.0469-.07-.2129-.1915-.7333-.2363-.9238-.3726-1.6023.776-2.6562 1.129-3.8047.028-.0925.0534-.1819.0702-.2715.042-.21.067-.423.0781-.6387 0-1.8264-.9882-2.6303-1.7754-3.5996C10.1794.5643 9.3107.0003 9.3107.0003Zm6.2754 6.0175s-.709.3366-1.2188.8829c-.4454.4818-.8635.8789-1.2949 1.8593-.028.14-.0518.2863-.0742.4375-.2325 1.6416 1.1473 3.1446.7187 5.1895-.112.535-.3554.7123-.7812 1.6367-.5098 1.1065-.383 2.588.3594 3.5293.6723.8488 1.879 1.2321 3.0527.9492 2.1065-.5042 3.0646-2.2822 2.8965-4.2851-.1317-1.58-.8154-2.7536-2.754-4.961-.9607-1.0925-1.6072-2.409-1.5624-3.4062.1373-1.2074.6582-1.832.6582-1.832zM4.8928 15.1936c-.0222.0145-.0439.0614-.0586.1602a.0469.0469 0 0 1-.0059.0195v.01c-.1148.5406-.1649 1.823.1153 2.9687.353 1.4427 1.4175 3.902 4.412 5.129 2.5184 1.0336 5.718.5411 7.8497-1.627.5294-.5435.408-.4897-.4883-.2012v-.002c-1.1121.3558-3.5182.5463-4.7676-1-1.5239-1.8852-.4302-3.3633-1.3574-3.1504-3.6164.8348-5.2667-1.4657-5.5469-2.1016-.0023-.002-.0857-.2487-.1523-.205z";
const CLOUDFLARE = "M16.5088 16.8447c.1475-.5068.0908-.9707-.1553-1.3154-.2246-.3164-.6045-.499-1.0615-.5205l-8.6592-.1123a.1559.1559 0 0 1-.1333-.0713c-.0283-.042-.0351-.0986-.021-.1553.0278-.084.1123-.1484.2036-.1562l8.7359-.1123c1.0351-.0489 2.1601-.8868 2.5537-1.9136l.499-1.3013c.0215-.0561.0293-.1128.0147-.168-.5625-2.5463-2.835-4.4453-5.5499-4.4453-2.5039 0-4.6284 1.6177-5.3876 3.8614-.4927-.3658-1.1187-.5625-1.794-.499-1.2026.119-2.1665 1.083-2.2861 2.2856-.0283.31-.0069.6128.0635.894C1.5683 13.171 0 14.7754 0 16.752c0 .1748.0142.3515.0352.5273.0141.083.0844.1475.1689.1475h15.9814c.0909 0 .1758-.0645.2032-.1553l.12-.4268zm2.7568-5.5634c-.0771 0-.1611 0-.2383.0112-.0566 0-.1054.0415-.127.0976l-.3378 1.1744c-.1475.5068-.0918.9707.1543 1.3164.2256.3164.6055.498 1.0625.5195l1.8437.1133c.0557 0 .1055.0263.1329.0703.0283.043.0351.1074.0214.1562-.0283.084-.1132.1485-.204.1553l-1.921.1123c-1.041.0488-2.1582.8867-2.5527 1.914l-.1406.3585c-.0283.0713.0215.1416.0986.1416h6.5977c.0771 0 .1474-.0489.169-.126.1122-.4082.1757-.837.1757-1.2803 0-2.6025-2.125-4.727-4.7344-4.727";
const AMAZON_S3 = "M20.913 13.147l.12-.895c.947.576 1.258.922 1.354 1.071-.16.031-.562.046-1.474-.176zm-2.174 7.988a.547.547 0 0 0-.005.073c0 .084-.207.405-1.124.768a10.28 10.28 0 0 1-1.438.432c-1.405.325-3.128.504-4.853.504-4.612 0-7.412-1.184-7.412-1.704a.547.547 0 0 0-.005-.073L1.81 5.602c.135.078.28.154.432.227.042.02.086.038.128.057.134.062.272.122.417.18l.179.069c.154.058.314.114.478.168.043.013.084.029.13.043.207.065.423.127.646.187l.176.044c.175.044.353.087.534.127a23.414 23.414 0 0 0 .843.17l.121.023c.252.045.508.085.768.122.071.011.144.02.216.03.2.027.4.053.604.077l.24.027c.245.026.49.05.74.07l.081.009c.275.022.552.04.83.056l.233.012c.21.01.422.018.633.025a33.088 33.088 0 0 0 2.795-.026l.232-.011c.278-.016.555-.034.83-.056l.08-.008c.25-.02.497-.045.742-.072l.238-.026c.205-.024.408-.05.609-.077.07-.01.141-.019.211-.03.261-.037.519-.078.772-.122l.111-.02c.215-.04.427-.082.634-.125l.212-.047c.186-.041.368-.085.546-.13l.166-.042c.225-.06.444-.122.654-.189.04-.012.077-.026.115-.038a10.6 10.6 0 0 0 .493-.173c.058-.021.114-.044.17-.066.15-.06.293-.12.43-.185.038-.017.079-.034.116-.052.153-.073.3-.15.436-.228l-.976 7.245c-2.488-.78-5.805-2.292-7.311-3a1.09 1.09 0 0 0-1.088-1.085c-.6 0-1.088.489-1.088 1.088 0 .6.488 1.089 1.088 1.089.196 0 .378-.056.537-.148 1.72.812 5.144 2.367 7.715 3.15zm-7.42-20.047c5.677 0 9.676 1.759 9.75 2.736l-.014.113c-.01.033-.031.067-.048.101-.015.028-.026.057-.047.087-.024.033-.058.068-.09.102-.028.03-.051.06-.084.09-.038.035-.087.07-.133.105-.04.03-.074.06-.119.091-.053.036-.116.071-.177.107-.05.03-.095.06-.15.09-.068.036-.147.073-.222.11-.059.028-.114.057-.177.085-.084.038-.177.074-.268.111-.068.027-.13.054-.203.082-.097.036-.205.072-.31.107-.075.026-.148.053-.228.079-.111.035-.233.069-.35.103-.085.024-.165.05-.253.073-.124.034-.258.065-.389.098-.093.022-.181.046-.278.068-.139.032-.287.061-.433.091-.098.02-.191.041-.293.06-.155.03-.32.057-.482.084-.1.018-.198.036-.302.052-.166.026-.342.048-.515.072-.11.014-.213.03-.325.044-.181.023-.372.041-.56.06-.11.012-.218.025-.332.036-.188.016-.386.029-.58.043-.122.009-.24.02-.364.028-.207.012-.422.02-.635.028-.12.005-.234.012-.354.016a35.605 35.605 0 0 1-2.069 0c-.12-.004-.234-.011-.352-.016-.214-.008-.43-.016-.637-.028-.122-.008-.238-.02-.36-.027-.195-.015-.394-.028-.584-.044-.11-.01-.215-.024-.324-.035-.19-.02-.384-.038-.568-.06l-.315-.044c-.176-.024-.355-.046-.525-.073-.1-.015-.192-.033-.29-.05-.167-.028-.335-.055-.494-.086-.096-.018-.183-.038-.276-.056-.151-.032-.305-.062-.45-.095-.09-.02-.173-.043-.26-.064-.138-.034-.277-.067-.407-.102-.082-.022-.157-.046-.235-.069a11.75 11.75 0 0 1-.368-.108c-.075-.024-.141-.049-.213-.073-.11-.037-.223-.075-.325-.113-.067-.025-.125-.051-.188-.077-.096-.038-.195-.076-.282-.115-.06-.027-.11-.054-.166-.08-.08-.039-.162-.077-.233-.116-.052-.028-.094-.055-.142-.084-.063-.038-.13-.075-.185-.113-.043-.029-.075-.058-.113-.086-.048-.037-.098-.073-.139-.11-.032-.029-.054-.057-.08-.087-.033-.035-.069-.07-.093-.104-.02-.03-.031-.058-.046-.086-.018-.035-.039-.068-.049-.102l-.015-.113c.076-.977 4.074-2.736 9.748-2.736zm12.182 12.124c-.118-.628-.84-1.291-2.31-2.128l.963-7.16a.531.531 0 0 0 .005-.073C22.16 1.581 16.447 0 11.32 0 6.194 0 .482 1.581.482 3.851a.58.58 0 0 0 .005.072L2.819 21.25c.071 2.002 5.236 2.75 8.5 2.75 1.805 0 3.615-.188 5.098-.531.598-.138 1.133-.3 1.592-.48 1.18-.467 1.789-1.053 1.813-1.739l.945-7.018c.557.131 1.016.197 1.389.197.54 0 .902-.137 1.134-.413a.956.956 0 0 0 .21-.804Z";
const WASABI = "M20.483 3.517A11.91 11.91 0 0 0 12 0a11.91 11.91 0 0 0-8.483 3.517A11.91 11.91 0 0 0 0 12a11.91 11.91 0 0 0 3.517 8.483A11.91 11.91 0 0 0 12 24a11.91 11.91 0 0 0 8.483-3.517A11.91 11.91 0 0 0 24 12a11.91 11.91 0 0 0-3.517-8.483Zm1.29 7.387-5.16-4.683-5.285 4.984-2.774 2.615V9.932l4.206-3.994 3.146-2.969c3.163 1.379 5.478 4.365 5.867 7.935zm-.088 2.828a10.632 10.632 0 0 1-1.025 2.951l-2.952-2.668v-3.87Zm-8.183-11.47-2.227 2.103-2.739 2.598v-4.17A9.798 9.798 0 0 1 12 2.155c.513 0 1.007.035 1.502.106zM6.398 13.891l-4.083-3.658a9.744 9.744 0 0 1 1.078-2.987L6.398 9.95zm0-9.968v3.129l-1.75-1.573a8.623 8.623 0 0 1 1.75-1.556Zm-4.189 9.102 5.284 4.736 5.302-4.983 2.74-2.598v3.817l-7.423 7.016a9.823 9.823 0 0 1-5.903-7.988Zm8.306 8.695 5.02-4.754v4.206a9.833 9.833 0 0 1-3.553.654c-.495 0-.99-.035-1.467-.106zm7.176-1.714v-3.11l1.714 1.555a9.604 9.604 0 0 1-1.714 1.555z";
const NEXTCLOUD = "M12.018 6.537c-2.5 0-4.6 1.712-5.241 4.015-.56-1.232-1.793-2.105-3.225-2.105A3.569 3.569 0 0 0 0 12a3.569 3.569 0 0 0 3.552 3.553c1.432 0 2.664-.874 3.224-2.106.641 2.304 2.742 4.016 5.242 4.016 2.487 0 4.576-1.693 5.231-3.977.569 1.21 1.783 2.067 3.198 2.067A3.568 3.568 0 0 0 24 12a3.569 3.569 0 0 0-3.553-3.553c-1.416 0-2.63.858-3.199 2.067-.654-2.284-2.743-3.978-5.23-3.977zm0 2.085c1.878 0 3.378 1.5 3.378 3.378 0 1.878-1.5 3.378-3.378 3.378A3.362 3.362 0 0 1 8.641 12c0-1.878 1.5-3.378 3.377-3.378zm-8.466 1.91c.822 0 1.467.645 1.467 1.468s-.644 1.467-1.467 1.468A1.452 1.452 0 0 1 2.085 12c0-.823.644-1.467 1.467-1.467zm16.895 0c.823 0 1.468.645 1.468 1.468s-.645 1.468-1.468 1.468A1.452 1.452 0 0 1 18.98 12c0-.823.644-1.467 1.467-1.467z";

const BUCKET: Field = { key: "bucket", label: "Bucket", placeholder: "tinta-respaldo" };
const ACCESS: Field = { key: "access_key", label: "Access Key ID" };
const SECRET: Field = { key: "secret_key", label: "Secret Access Key", secret: true };
const USER: Field = { key: "user", label: "Usuario" };
const APP_PASSWORD: Field = { key: "password", label: "Contraseña de aplicación", secret: true, hint: "Créala en la configuración de seguridad del servicio; no uses la contraseña de tu cuenta." };

export const PROVIDERS: Provider[] = [
  {
    id: "b2", name: "Backblaze B2", kind: "s3", tag: "10 GB gratis",
    help: "https://www.backblaze.com/docs/cloud-storage-create-and-manage-app-keys",
    fields: [
      { key: "region", label: "Región", placeholder: "us-west-004", hint: "Aparece en el endpoint del bucket (s3.us-west-004.backblazeb2.com)." },
      BUCKET,
      { key: "access_key", label: "keyID" },
      { key: "secret_key", label: "applicationKey", secret: true },
    ],
    logo: brand("E21E29", BACKBLAZE),
  },
  {
    id: "r2", name: "Cloudflare R2", kind: "s3", tag: "10 GB gratis",
    help: "https://developers.cloudflare.com/r2/api/tokens/",
    fields: [{ key: "account", label: "Account ID", placeholder: "El identificador de tu cuenta de Cloudflare" }, BUCKET, ACCESS, SECRET],
    logo: brand("F38020", CLOUDFLARE),
  },
  {
    id: "s3", name: "Amazon S3", kind: "s3", tag: "de pago",
    help: "https://docs.aws.amazon.com/IAM/latest/UserGuide/id_credentials_access-keys.html",
    fields: [{ key: "region", label: "Región", placeholder: "eu-west-1" }, BUCKET, ACCESS, SECRET],
    logo: brand("569A31", AMAZON_S3),
  },
  {
    id: "wasabi", name: "Wasabi", kind: "s3", tag: "de pago",
    help: "https://docs.wasabi.com/docs/creating-a-new-access-key",
    fields: [{ key: "region", label: "Región", placeholder: "eu-central-1" }, BUCKET, ACCESS, SECRET],
    logo: brand("01CD3E", WASABI),
  },
  {
    id: "koofr", name: "Koofr", kind: "webdav", tag: "10 GB gratis",
    help: "https://koofr.eu/help/koofr_with_webdav/",
    fields: [{ key: "user", label: "Correo de tu cuenta", placeholder: "ana@ejemplo.org" }, APP_PASSWORD],
    logo: koofrMark,
  },
  {
    id: "nextcloud", name: "Nextcloud", kind: "webdav", tag: "tu servidor",
    help: "https://docs.nextcloud.com/server/latest/user_manual/en/files/access_webdav.html",
    fields: [{ key: "server", label: "Servidor", placeholder: "nube.ejemplo.org" }, USER, APP_PASSWORD],
    logo: brand("0082C9", NEXTCLOUD),
  },
  {
    id: "s3-otro", name: "Otro S3", kind: "s3", tag: "MinIO…", help: "",
    fields: [
      { key: "endpoint", label: "Endpoint", placeholder: "https://s3.ejemplo.org", hint: "Solo HTTPS (o http://localhost para pruebas)." },
      { key: "region", label: "Región", placeholder: "us-east-1", optional: true },
      BUCKET, ACCESS, SECRET,
    ],
    logo: plain(icons.server),
  },
  {
    id: "webdav-otro", name: "Otro WebDAV", kind: "webdav", tag: "URL propia", help: "",
    fields: [
      { key: "url", label: "URL de la carpeta", placeholder: "https://dav.ejemplo.org/tinta/", hint: "Solo HTTPS (o http://localhost para pruebas)." },
      USER, { ...APP_PASSWORD, label: "Contraseña", hint: undefined },
    ],
    logo: plain(icons.globe),
  },
];

export const providerById = (id: string): Provider | undefined => PROVIDERS.find((p) => p.id === id);

/** Quita las barras finales. */
const noSlash = (s: string) => s.replace(/\/+$/, "");

/** Credenciales para `POST /api/nube/destinos` a partir de lo escrito en el formulario. */
export function credsFrom(p: Provider, values: Record<string, string>): S3Creds | WebDavCreds {
  const v = (k: string) => (values[k] ?? "").trim();
  if (p.kind === "s3") {
    const region = v("region");
    const endpoint = {
      b2: `https://s3.${region}.backblazeb2.com`,
      r2: `https://${v("account")}.r2.cloudflarestorage.com`,
      s3: `https://s3.${region}.amazonaws.com`,
      wasabi: `https://s3.${region}.wasabisys.com`,
    }[p.id as string] ?? noSlash(v("endpoint"));
    return {
      kind: "s3", endpoint,
      region: p.id === "r2" ? "auto" : region || "us-east-1",
      bucket: v("bucket"), access_key: v("access_key"), secret_key: v("secret_key"),
    };
  }
  let url = v("url");
  if (p.id === "koofr") url = "https://app.koofr.net/dav/Koofr/";
  if (p.id === "nextcloud") {
    const server = noSlash(v("server"));
    const base = /^https?:\/\//i.test(server) ? server : `https://${server}`;
    url = `${base}/remote.php/dav/files/${encodeURIComponent(v("user"))}/`;
  }
  return { kind: "webdav", url, user: v("user"), password: v("password") };
}
