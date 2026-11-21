package app.tinta.movil

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Android 15 dibuja la app de borde a borde y el WebView no recibe los márgenes seguros:
    // se dejan aquí para la barra de estado, la de navegación, el recorte de cámara y el teclado.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { v, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(Bridge(webView), "TintaAndroid")
  }

  /** Lo que la página de Tinta (`/movil`) puede pedirle a Android. Solo responde a esa página. */
  inner class Bridge(private val webView: WebView) {
    /** Origen de la página actual si es el servidor local de Tinta (`http://127.0.0.1:<puerto>`). */
    private fun localOrigin(): String? {
      val url = webView.url ?: return null
      val m = Regex("^(http://127\\.0\\.0\\.1:\\d+)/").find(url) ?: return null
      return m.groupValues[1]
    }

    @JavascriptInterface
    fun openUrl(url: String) {
      runOnUiThread {
        if (localOrigin() == null || !url.startsWith("https://")) return@runOnUiThread
        try {
          startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        } catch (_: ActivityNotFoundException) {
          Toast.makeText(this@MainActivity, "No hay un navegador para abrir el enlace", Toast.LENGTH_SHORT).show()
        }
      }
    }

    /** Baja el PDF del servidor local a la caché y abre el menú de compartir del sistema. */
    @JavascriptInterface
    fun sharePdf(path: String, fileName: String) {
      if (!Regex("^/api/projects/[^/?#]+/pdf$").matches(path)) return
      runOnUiThread {
        val origin = localOrigin() ?: return@runOnUiThread
        Thread {
          try {
            val dir = File(cacheDir, "compartir").apply { mkdirs() }
            dir.listFiles()?.forEach { it.delete() }
            val safe = fileName.replace(Regex("[^\\p{L}\\p{N} ._()-]"), "_").take(120)
              .ifBlank { "documento.pdf" }.let { if (it.endsWith(".pdf")) it else "$it.pdf" }
            val out = File(dir, safe)
            val conn = URL(origin + path).openConnection() as HttpURLConnection
            try {
              if (conn.responseCode != 200) throw Exception("HTTP ${conn.responseCode}")
              conn.inputStream.use { input -> out.outputStream().use { input.copyTo(it) } }
            } finally {
              conn.disconnect()
            }
            val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", out)
            val send = Intent(Intent.ACTION_SEND).apply {
              type = "application/pdf"
              putExtra(Intent.EXTRA_STREAM, uri)
              addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            runOnUiThread { startActivity(Intent.createChooser(send, "Compartir PDF")) }
          } catch (e: Exception) {
            runOnUiThread {
              Toast.makeText(this@MainActivity, "No se pudo compartir el PDF", Toast.LENGTH_SHORT).show()
            }
          }
        }.start()
      }
    }
  }
}
