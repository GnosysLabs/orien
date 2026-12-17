// Exercise the packed WebKit renderer in an empty, ephemeral context. No wallet data.
#include <webkit2/webkit2.h>
#include <stdint.h>
#include <stdlib.h>
static int result = 1;

static void snapshot(GObject *obj, GAsyncResult *res, gpointer unused) {
    GError *error = NULL;
    cairo_surface_t *image = webkit_web_view_get_snapshot_finish(WEBKIT_WEB_VIEW(obj), res, &error);
    if (!image) g_error("Cannot read rendered page: %s", error->message);
    if (cairo_surface_get_type(image) != CAIRO_SURFACE_TYPE_IMAGE) g_error("Unsupported surface");
    cairo_surface_flush(image);
    int width = cairo_image_surface_get_width(image), height = cairo_image_surface_get_height(image);
    if (width < 80 || height < 80) g_error("Empty viewport");
    const unsigned char *bytes = cairo_image_surface_get_data(image);
    unsigned stride = cairo_image_surface_get_stride(image);
    const uint32_t *row = (const uint32_t *)(bytes + height / 2 * stride);
    if ((row[width / 4] & 0xffffff) != 0x00ff00 ||
        (row[3 * width / 4] & 0xffffff) != 0x0000ff) g_error("Unexpected pixels");
    cairo_surface_destroy(image);
    puts("Verified two distinct colors rendered by bundled WebKit after JavaScript ran");
    result = 0;
    gtk_main_quit();
}

static void ready(WebKitWebView *view, GParamSpec *spec, gpointer unused) {
    if (!g_strcmp0(webkit_web_view_get_title(view), "ready"))
        webkit_web_view_get_snapshot(view, WEBKIT_SNAPSHOT_REGION_VISIBLE,
            WEBKIT_SNAPSHOT_OPTIONS_NONE, NULL, snapshot, NULL);
}
static void crashed(WebKitWebView *view, WebKitWebProcessTerminationReason reason, gpointer unused) {
    g_error("Web process terminated (%d)", reason);
}
int main(int argc, char **argv) {
    gtk_init(&argc, &argv);
    GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_default_size(GTK_WINDOW(window), 640, 480);
    WebKitWebView *view = WEBKIT_WEB_VIEW(webkit_web_view_new_with_context(webkit_web_context_new_ephemeral()));
    gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));
    g_signal_connect(view, "web-process-terminated", G_CALLBACK(crashed), NULL);
    g_signal_connect(view, "notify::title", G_CALLBACK(ready), NULL);
    gtk_widget_show_all(window);
    webkit_web_view_load_html(view,
        "<!doctype html><body style='margin:0;background:#0f0'><div style='margin-left:50%;height:100vh'></div>"
        "<script>document.querySelector('div').style.background='#00f';"
        "requestAnimationFrame(()=>requestAnimationFrame(()=>document.title='ready'))</script>", NULL);
    gtk_main();
    return result;
}
