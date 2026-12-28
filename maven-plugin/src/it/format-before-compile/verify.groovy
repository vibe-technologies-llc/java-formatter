def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains('Reformatted: src/main/java/demo/App.java')
assert log.indexOf(':format (default) @ format-before-compile') < log.indexOf(':compile (default-compile)')
assert log.indexOf(':compile (default-compile)') < log.indexOf(':check (default) @ format-before-compile')
assert read('src/main/java/demo/App.java') == """package demo;

public class App {

    public static void main(String[] args) {
        int x = 1;

        System.out.println(x);
    }
}
"""
