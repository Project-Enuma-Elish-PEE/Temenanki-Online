import javax.swing.*;
import javax.swing.border.EmptyBorder;
import javax.swing.filechooser.FileNameExtensionFilter;
import java.awt.*;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeUnit;

/**
 * Launcher do Temenanki server: escolhe o mundo, a porta e o chunk, inicia o
 * servidor Rust como processo filho e mostra a saída. Swing puro, Java 17+.
 *
 *   javac -d out *.java
 *   java -cp out ServerLauncher
 */
public final class ServerLauncher extends JFrame {
    private final JTextField binary = new JTextField("server/target/release/temenanki-server", 30);
    private final JTextField cwd = new JTextField("..", 30);
    private final JTextField worldFile = new JTextField("", 30);
    private final JSpinner port = new JSpinner(new SpinnerNumberModel(7777, 1, 65535, 1));
    private final JSpinner chunk = new JSpinner(new SpinnerNumberModel(64, 8, 512, 8));
    private final JButton start = new JButton("Iniciar servidor");
    private final JButton stop = new JButton("Parar");
    private final JLabel status = new JLabel(" parado");
    private final JTextArea log = new JTextArea(14, 90);
    private volatile Process proc;

    private ServerLauncher() {
        super("Temenanki server launcher");
        log.setEditable(false);
        log.setFont(new Font(Font.MONOSPACED, Font.PLAIN, 12));
        start.addActionListener(e -> startServer());
        stop.addActionListener(e -> stopServer());
        setRunning(false);

        JPanel form = new JPanel(new GridBagLayout());
        form.setBorder(new EmptyBorder(8, 8, 8, 8));
        int y = 0;
        y = row(form, "Executável do servidor", binary, y);
        y = row(form, "Pasta de trabalho", cwd, y);
        y = row(form, "Mundo .bin", worldRow(), y);
        y = row(form, "Porta", port, y);
        y = row(form, "Chunk (células)", chunk, y);

        JPanel buttons = new JPanel(new FlowLayout(FlowLayout.RIGHT, 8, 6));
        buttons.add(stop);
        buttons.add(start);
        buttons.add(status);

        setLayout(new BorderLayout());
        add(form, BorderLayout.NORTH);
        add(new JScrollPane(log), BorderLayout.CENTER);
        add(buttons, BorderLayout.SOUTH);
        setSize(900, 560);
        setLocationRelativeTo(null);
        setDefaultCloseOperation(EXIT_ON_CLOSE);
    }

    private JPanel worldRow() {
        JButton pick = new JButton("…");
        pick.addActionListener(e -> {
            JFileChooser fc = new JFileChooser(workDir().toFile());
            fc.setFileFilter(new FileNameExtensionFilter("Mundo (.bin)", "bin"));
            if (fc.showOpenDialog(this) == JFileChooser.APPROVE_OPTION) {
                worldFile.setText(fc.getSelectedFile().getAbsolutePath());
            }
        });
        JPanel p = new JPanel(new FlowLayout(FlowLayout.LEFT, 4, 0));
        p.add(worldFile);
        p.add(pick);
        return p;
    }

    private static int row(JPanel p, String label, JComponent comp, int y) {
        GridBagConstraints c = new GridBagConstraints();
        c.gridy = y;
        c.insets = new Insets(3, 6, 3, 6);
        c.anchor = GridBagConstraints.WEST;
        c.gridx = 0;
        p.add(new JLabel(label), c);
        c.gridx = 1;
        c.weightx = 1;
        c.fill = GridBagConstraints.HORIZONTAL;
        p.add(comp, c);
        return y + 1;
    }

    private Path workDir() {
        Path p = Path.of(cwd.getText().trim().isEmpty() ? ".." : cwd.getText().trim());
        if (!p.isAbsolute()) p = Path.of(System.getProperty("user.dir")).resolve(p);
        return p.normalize();
    }

    private Path exe() {
        Path b = Path.of(binary.getText().trim());
        if (!b.isAbsolute()) b = workDir().resolve(b);
        return b.normalize();
    }

    private void startServer() {
        // um servidor novo mata o atual antes de subir
        Process old = proc;
        if (old != null && old.isAlive()) {
            append("[matando o servidor anterior]");
            old.destroy();
            try {
                if (!old.waitFor(5, TimeUnit.SECONDS)) old.destroyForcibly();
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            proc = null;
        }
        String world = worldFile.getText().trim();
        if (world.isEmpty()) {
            append("escolha um mundo .bin primeiro");
            return;
        }
        List<String> cmd = new ArrayList<>();
        cmd.add(exe().toString());
        cmd.add("--world-file");
        cmd.add(world);
        cmd.add("--port");
        cmd.add(String.valueOf(port.getValue()));
        cmd.add("--chunk");
        cmd.add(String.valueOf(chunk.getValue()));
        append("$ " + String.join(" ", cmd));
        try {
            Process p = new ProcessBuilder(cmd)
                .directory(workDir().toFile())
                .redirectErrorStream(true)
                .start();
            proc = p;
            setRunning(true);
            Thread t = new Thread(() -> {
                try (BufferedReader r = new BufferedReader(
                    new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
                    String line;
                    while ((line = r.readLine()) != null) {
                        String l = line;
                        SwingUtilities.invokeLater(() -> append(l));
                    }
                } catch (IOException ignored) {
                    // processo encerrado
                }
                try {
                    p.waitFor();
                } catch (InterruptedException ignored) {
                    Thread.currentThread().interrupt();
                }
                SwingUtilities.invokeLater(() -> {
                    if (proc != p) return; // já foi trocado por outro servidor
                    append("[servidor terminou]");
                    proc = null;
                    setRunning(false);
                });
            }, "server-output");
            t.setDaemon(true);
            t.start();
        } catch (IOException e) {
            append("erro ao iniciar: " + e.getMessage());
            setRunning(false);
        }
    }

    private void stopServer() {
        Process p = proc;
        if (p != null) p.destroy();
    }

    private boolean isRunning() {
        Process p = proc;
        return p != null && p.isAlive();
    }

    private void setRunning(boolean r) {
        start.setEnabled(true);
        start.setText(r ? "Reiniciar servidor" : "Iniciar servidor");
        stop.setEnabled(r);
        status.setText(r ? " rodando" : " parado");
    }

    private void append(String line) {
        log.append(line + "\n");
        log.setCaretPosition(log.getDocument().getLength());
    }

    public static void main(String[] args) {
        try {
            UIManager.setLookAndFeel(UIManager.getSystemLookAndFeelClassName());
        } catch (Exception ignored) {
            // visual padrão
        }
        SwingUtilities.invokeLater(() -> new ServerLauncher().setVisible(true));
    }
}
