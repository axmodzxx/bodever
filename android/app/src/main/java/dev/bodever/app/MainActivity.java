package dev.bodever.app;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.BufferedReader;
import java.io.File;
import java.io.InputStreamReader;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Test harness: runs the bodever Rust binary (shipped as libbodever.so) and shows its live output. */
public class MainActivity extends Activity {
    private static final int MAX_CHARS = 20000;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private TextView out;
    private ScrollView scroll;
    private final List<Button> buttons = new ArrayList<>();
    private final StringBuilder log = new StringBuilder();

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(72, 96, 48, 32);

        TextView title = new TextView(this);
        title.setText("bodever core test");
        title.setTextSize(22);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        root.addView(title);

        root.addView(button("Run self-test", "selftest"));
        root.addView(button("Run benchmark", "bench"));
        root.addView(button("Install 1.21.11 + Fabric (online)",
                "install-version", "1.21.11", "--fabric",
                "--root", rootDir(), "--user", "Player", "--arch", "arm64"));

        out = new TextView(this);
        out.setTypeface(Typeface.MONOSPACE);
        out.setTextSize(12);
        out.setTextIsSelectable(true);
        out.setText(header() + "Tap a button to start.");

        scroll = new ScrollView(this);
        scroll.addView(out);
        root.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        setContentView(root);
    }

    private String rootDir() {
        return new File(getFilesDir(), "bodever").getPath();
    }

    private Button button(String label, String... args) {
        Button b = new Button(this);
        b.setText(label);
        b.setOnClickListener(v -> run(args));
        buttons.add(b);
        return b;
    }

    private String header() {
        return "Device: " + Build.MANUFACTURER + " " + Build.MODEL
                + "\nAndroid " + Build.VERSION.RELEASE + " (API " + Build.VERSION.SDK_INT + ")"
                + "\nABIs: " + Arrays.toString(Build.SUPPORTED_ABIS) + "\n\n";
    }

    private void setBusy(boolean busy) {
        for (Button b : buttons) b.setEnabled(!busy);
    }

    private void show() {
        String text = log.length() > MAX_CHARS ? "...\n" + log.substring(log.length() - MAX_CHARS) : log.toString();
        out.setText(header() + text);
        scroll.post(() -> scroll.fullScroll(ScrollView.FOCUS_DOWN));
    }

    private void run(String... args) {
        setBusy(true);
        log.setLength(0);
        log.append("$ bodever ").append(String.join(" ", args)).append("\n\n");
        show();
        new Thread(() -> {
            exec(args);
            ui.post(() -> setBusy(false));
        }).start();
    }

    private void append(String line) {
        ui.post(() -> {
            log.append(line);
            show();
        });
    }

    private void exec(String... args) {
        File bin = new File(getApplicationInfo().nativeLibraryDir, "libbodever.so");
        if (!bin.exists()) {
            append("Binary not found: " + bin + "\n");
            return;
        }
        try {
            List<String> cmd = new ArrayList<>();
            cmd.add(bin.getPath());
            cmd.addAll(Arrays.asList(args));
            Process p = new ProcessBuilder(cmd).redirectErrorStream(true).start();
            try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream()))) {
                String line;
                while ((line = r.readLine()) != null) {
                    append(line + "\n");
                }
            }
            append("\n[exit code " + p.waitFor() + "]\n");
        } catch (Exception e) {
            append("Failed to run binary: " + e + "\n");
        }
    }
}
