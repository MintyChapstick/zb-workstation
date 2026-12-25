import java.awt.*;
import java.awt.event.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.List;
import javax.swing.*;
import javax.swing.border.*;

/** ZB Workstation editor — Win95 node canvas over the Rust zbnode core.
 *  The GUI owns no semantics: it edits graph JSON and calls the compiler.
 *  Usage: java -jar Workstation.jar [path-to-zbnode] [graph.json] */
public class Workstation {
    static final Color TEAL = new Color(0,128,128), GRAY = new Color(192,192,192),
        NAVY = new Color(0,0,128);
    // Blender/Unreal-style variable-type palette (shared with the Space)
    static final Color T_EXEC = Color.WHITE, T_JAVA = new Color(0x4d,0xa3,0xff),
        T_STRING = new Color(0xff,0x5d,0xa2), T_NUMBER = new Color(0x2e,0xcc,0x71),
        T_BOOL = new Color(0xe7,0x4c,0x3c), T_LUA = new Color(0x9b,0x59,0xb6),
        T_EVENT = new Color(0xf3,0x9c,0x12), T_FILE = new Color(0xf1,0xc4,0x0f),
        T_ANY = new Color(0x95,0xa5,0xa6);
    static Color typeColor(String nodeType) {
        return switch (nodeType) {
            case "patch", "exposer", "watch" -> T_JAVA;
            case "lua_global", "lua_file" -> T_LUA;
            case "event_hook" -> T_EVENT;
            default -> nodeType.startsWith("plugin:") ? T_STRING : T_ANY;
        };
    }
    static class Node {
        String id, type; int x, y; LinkedHashMap<String,String> params = new LinkedHashMap<>();
        Node(String id, String type, int x, int y) { this.id=id; this.type=type; this.x=x; this.y=y; }
    }
    final List<Node> nodes = new ArrayList<>();
    final List<String[]> edges = new ArrayList<>();
    Node selected, wireFrom;
    String zbnode = "zbnode";
    JTextArea log = new JTextArea(), inspector = new JTextArea();
    JTextField modId = new JTextField("HelloZB", 10), pkg = new JTextField("com.example.hellozb", 18);
    Canvas canvas;

    static JButton btn(String t) {
        JButton b = new JButton(t); b.setBackground(GRAY);
        b.setBorder(BorderFactory.createBevelBorder(BevelBorder.RAISED)); return b;
    }
    class Canvas extends JPanel {
        Point dragOff;
        Canvas() {
            setBackground(TEAL);
            setBorder(BorderFactory.createBevelBorder(BevelBorder.LOWERED));
            addMouseListener(new MouseAdapter() {
                public void mousePressed(MouseEvent e) {
                    Node hit = hit(e.getX(), e.getY());
                    if (wireFrom != null && hit != null && hit != wireFrom) {
                        edges.add(new String[]{wireFrom.id, hit.id});
                        log.append("wired " + wireFrom.id + " -> " + hit.id + "\n");
                        wireFrom = null;
                    } else {
                        selected = hit;
                        if (hit != null) { dragOff = new Point(e.getX()-hit.x, e.getY()-hit.y); showInspector(); }
                    }
                    repaint();
                }
            });
            addMouseMotionListener(new MouseMotionAdapter() {
                public void mouseDragged(MouseEvent e) {
                    if (selected != null && dragOff != null) {
                        selected.x = e.getX()-dragOff.x; selected.y = e.getY()-dragOff.y; repaint();
                    }
                }
            });
        }
        Node hit(int mx, int my) {
            for (int i = nodes.size()-1; i >= 0; i--) {
                Node n = nodes.get(i);
                if (mx >= n.x && mx < n.x+170 && my >= n.y && my < n.y+54) return n;
            }
            return null;
        }
        protected void paintComponent(Graphics g) {
            super.paintComponent(g);
            for (String[] e : edges) {
                Node a = byId(e[0]), b = byId(e[1]);
                if (a != null && b != null) {
                    g.setColor(typeColor(a.type));
                    ((Graphics2D) g).setStroke(new BasicStroke(2));
                    g.drawLine(a.x+170, a.y+27, b.x, b.y+27);
                    ((Graphics2D) g).setStroke(new BasicStroke(1));
                }
            }
            for (Node n : nodes) {
                g.setColor(GRAY); g.fillRect(n.x, n.y, 170, 54);
                g.setColor(n == selected ? Color.RED : NAVY); g.fillRect(n.x, n.y, 170, 18);
                g.setColor(Color.WHITE); g.drawString(n.type + "  " + n.id, n.x+6, n.y+13);
                g.setColor(Color.BLACK);
                String sub = n.params.getOrDefault("className",
                    n.params.getOrDefault("event", n.params.getOrDefault("name", "")));
                g.drawString(sub.length() > 26 ? sub.substring(0,26) : sub, n.x+6, n.y+36);
                g.setColor(typeColor(n.type)); g.fillRect(n.x, n.y+50, 170, 4);
                g.setColor(T_EXEC); g.fillOval(n.x-5, n.y+22, 10, 10);
                g.setColor(typeColor(n.type)); g.fillOval(n.x+165, n.y+22, 10, 10);
                g.setColor(Color.BLACK); g.drawOval(n.x-5, n.y+22, 10, 10); g.drawOval(n.x+165, n.y+22, 10, 10);
                g.setColor(Color.BLACK); g.drawRect(n.x, n.y, 170, 54);
            }
            if (wireFrom != null) { g.setColor(Color.YELLOW);
                g.drawString("wiring from " + wireFrom.id + " — click target node", 10, 20); }
        }
    }
    Node byId(String id) { for (Node n : nodes) if (n.id.equals(id)) return n; return null; }
    void showInspector() {
        if (selected == null) { inspector.setText(""); return; }
        StringBuilder sb = new StringBuilder();
        selected.params.forEach((k,v) -> sb.append(k).append("=").append(v).append("\n"));
        inspector.setText(sb.toString());
    }
    void applyInspector() {
        if (selected == null) return;
        selected.params.clear();
        for (String line : inspector.getText().split("\n")) {
            int eq = line.indexOf('=');
            if (eq > 0) selected.params.put(line.substring(0,eq).trim(), line.substring(eq+1).trim());
        }
    }
    static String esc(String s) { return s.replace("\\","\\\\").replace("\"","\\\"")
        .replace("\n","\\n"); }
    String graphJson() {
        applyInspector();
        StringBuilder sb = new StringBuilder();
        sb.append("{\"name\":\"").append(esc(modId.getText())).append("\",\"id\":\"")
          .append(esc(modId.getText().trim())).append("\",\"pkg\":\"")
          .append(esc(pkg.getText().trim())).append("\",\"side\":\"both\",\"nodes\":[");
        for (int i = 0; i < nodes.size(); i++) {
            Node n = nodes.get(i);
            if (i > 0) sb.append(",");
            sb.append("{\"id\":\"").append(esc(n.id)).append("\",\"type\":\"").append(esc(n.type))
              .append("\",\"x\":").append(n.x).append(",\"y\":").append(n.y).append(",\"params\":{");
            int j = 0;
            for (var e : n.params.entrySet()) {
                if (j++ > 0) sb.append(",");
                sb.append("\"").append(esc(e.getKey())).append("\":\"").append(esc(e.getValue())).append("\"");
            }
            sb.append("}}");
        }
        sb.append("],\"edges\":[");
        for (int i = 0; i < edges.size(); i++) {
            if (i > 0) sb.append(",");
            sb.append("{\"from\":\"").append(esc(edges.get(i)[0]))
              .append("\",\"to\":\"").append(esc(edges.get(i)[1])).append("\"}");
        }
        return sb.append("]}").toString();
    }
    void addNode(String type) {
        String id = type.replace("plugin:","") + (nodes.size()+1);
        Node n = new Node(id, type, 40 + (nodes.size()%4)*200, 40 + (nodes.size()/4)*90);
        switch (type) {
            case "patch" -> { n.params.put("className","zombie.core.Core");
                n.params.put("methodName","init");
                n.params.put("onEnter","System.out.println(\"[mod] init\");"); }
            case "exposer" -> n.params.put("className","MyApi");
            case "lua_global" -> { n.params.put("name","myGlobal"); n.params.put("body","return \"hi\";"); }
            case "watch" -> { n.params.put("className","zombie.core.Core"); n.params.put("methodName","init"); }
            case "event_hook" -> { n.params.put("event","OnGameStart"); n.params.put("realm","client");
                n.params.put("body","print('[mod] started')"); }
            case "lua_file" -> { n.params.put("path","client/mymod.lua"); n.params.put("body","-- lua"); }
            default -> {}
        }
        nodes.add(n); selected = n; showInspector(); canvas.repaint();
    }
    void compile() {
        try {
            Path graph = Files.createTempFile("zb-graph", ".json");
            Files.writeString(graph, graphJson());
            Path out = Path.of("build");
            log.append("compiling via " + zbnode + " ...\n");
            Process p = new ProcessBuilder(zbnode, "compile", graph.toString(),
                "--out", out.toString(), "--plugins", "plugins")
                .redirectErrorStream(true).start();
            String output = new String(p.getInputStream().readAllBytes());
            p.waitFor();
            log.append(output);
            Path src = out.resolve("src");
            if (Files.isDirectory(src)) {
                try (var walk = Files.walk(src)) {
                    walk.filter(f -> f.toString().endsWith(".java")).sorted().forEach(f -> {
                        try { log.append("\n--- " + f + " ---\n" + Files.readString(f)); }
                        catch (IOException ignored) {}
                    });
                }
            }
        } catch (Exception e) { log.append("ERROR " + e + "\n"); }
        log.setCaretPosition(log.getDocument().getLength());
    }
    void launch() {
        JFrame frame = new JFrame("ZB Workstation 1.0 — ZombieBuddy node editor");
        frame.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);
        frame.setSize(1180, 760);
        canvas = new Canvas();
        JPanel palette = new JPanel(new FlowLayout(FlowLayout.LEFT));
        palette.setBackground(GRAY);
        for (String t : List.of("patch","exposer","lua_global","watch","event_hook","lua_file")) {
            JButton b = btn("+ " + t); b.addActionListener(e -> addNode(t)); palette.add(b);
        }
        JButton wire = btn("Wire"), del = btn("Delete"), comp = btn("Compile (Rust core)"),
                save = btn("Save graph"), catalog = btn("Catalog");
        wire.addActionListener(e -> { wireFrom = selected; canvas.repaint(); });
        del.addActionListener(e -> { if (selected != null) {
            edges.removeIf(ed -> ed[0].equals(selected.id) || ed[1].equals(selected.id));
            nodes.remove(selected); selected = null; canvas.repaint(); } });
        comp.addActionListener(e -> new Thread(this::compile).start());
        save.addActionListener(e -> {
            try { Files.writeString(Path.of("graph.json"), graphJson());
                  log.append("saved graph.json\n"); }
            catch (IOException ex) { log.append("ERROR " + ex + "\n"); } });
        catalog.addActionListener(e -> new Thread(() -> {
            try { Process p = new ProcessBuilder(zbnode, "catalog").redirectErrorStream(true).start();
                  log.append(new String(p.getInputStream().readAllBytes())); p.waitFor(); }
            catch (Exception ex) { log.append("ERROR " + ex + "\n"); } }).start());
        palette.add(wire); palette.add(del); palette.add(comp); palette.add(save); palette.add(catalog);
        palette.add(new JLabel("Mod ID:")); palette.add(modId);
        palette.add(new JLabel("Package:")); palette.add(pkg);
        inspector.setFont(new Font("Consolas", Font.PLAIN, 12));
        log.setFont(new Font("Consolas", Font.PLAIN, 12)); log.setEditable(false);
        log.setText("ZB Workstation: add nodes, drag to arrange, Wire to connect,\n"
            + "edit params (key=value) in the inspector, Compile runs the Rust core.\n"
            + "Generated Java sources appear here — no hidden codegen.\n"
            + "Type colors: white=exec, blue=Java, pink=String, green=Number,\n"
            + "red=Boolean, purple=Lua, orange=Event, yellow=File, gray=Any.\n");
        JSplitPane right = new JSplitPane(JSplitPane.VERTICAL_SPLIT,
            new JScrollPane(inspector), new JScrollPane(log));
        right.setDividerLocation(180);
        JSplitPane main = new JSplitPane(JSplitPane.HORIZONTAL_SPLIT, canvas, right);
        main.setDividerLocation(720);
        frame.add(palette, BorderLayout.NORTH);
        frame.add(main, BorderLayout.CENTER);
        addNode("patch"); addNode("exposer"); addNode("event_hook");
        edges.add(new String[]{nodes.get(0).id, nodes.get(1).id});
        frame.setLocationRelativeTo(null);
        frame.setVisible(true);
    }
    public static void main(String[] args) {
        Workstation w = new Workstation();
        if (args.length > 0) w.zbnode = args[0];
        if (GraphicsEnvironment.isHeadless()) {
            System.out.println("Headless: GUI needs a display. Core CLI: " + w.zbnode + " selftest");
            return;
        }
        SwingUtilities.invokeLater(w::launch);
    }
}
