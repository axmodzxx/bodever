package dev.bodever.app;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.BufferedReader;
import java.io.File;
import java.io.InputStreamReader;
import java.util.Arrays;

/** Test harness: runs the bodever Rust binary (shipped as libbodever.so) and shows its output. */
public class MainActivity extends Activity {
    private final Handler ui = new Handler(Looper.getMainLooper());
    private TextView out;
    private Button selftestBtn;
    private Button benchBtn;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(32, 96, 32, 32);

        TextView title = new TextView(this);
        title.setText("bodever core test");
        title.setTextSize(22);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        root.addView(title);

        selftestBtn = new Button(this);
        selftestBtn.setText("Run self-test");
        selftestBtn.setOnClickListener(v -> run("selftest"));
        root.addView(selftestBtn);

        benchBtn = new Button(this);
        benchBtn.setText("Run benchmark");
        benchBtn.setOnClickListener(v -> run("bench"));
        root.addView(benchBtn);

        out = new TextView(this);
        out.setTypeface(Typeface.MONOSPACE);
        out.setTextSize(12);
        out.setTextIsSelectable(true);
        out.setText(header() + "Tap a button to start.");

        ScrollView sv = new ScrollView(this);
        sv.addView(out);
        root.addView(sv, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        setContentView(root);
    }

    private String header() {
        return "Device: " + Build.MANUFACTURER + " " + Build.MODEL
                + "\nAndroid " + Build.VERSION.RELEASE + " (API " + Build.VERSION.SDK_INT + ")"
                + "\nABIs: " + Arrays.toString(Build.SUPPORTED_ABIS) + "\n\n";
    }

    private void run(String command) {
        selftestBtn.setEnabled(false);
        benchBtn.setEnabled(false);
        out.setText(header() + "Running " + command + " ...");
        new Thread(() -> {
            String result = exec(command);
            ui.post(() -> {
                out.setText(header() + result);
                selftestBtn.setEnabled(true);
                benchBtn.setEnabled(true);
            });
        }).start();
    }

    private String exec(String command) {
        File bin = new File(getApplicationInfo().nativeLibraryDir, "libbodever.so");
        if (!bin.exists()) {
            return "Binary not found: " + bin;
        }
        try {
            Process p = new ProcessBuilder(bin.getPath(), command).redirectErrorStream(true).start();
            StringBuilder sb = new StringBuilder();
            try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream()))) {
                String line;
                while ((line = r.readLine()) != null) {
                    sb.append(line).append('\n');
                }
            }
            int code = p.waitFor();
            return sb.append("\n[exit code ").append(code).append(']').toString();
        } catch (Exception e) {
            return "Failed to run binary: " + e;
        }
    }
}
