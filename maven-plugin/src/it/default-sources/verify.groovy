def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains('Reformatted: pom.xml')
assert log.contains('Reformatted: src/main/java/demo/App.java')
assert log.contains('Reformatted: src/test/java/demo/AppTest.java')
assert !log.contains('Generated.java')
assert !log.contains('Stray.java')
assert read('pom.xml') == read('formatted-pom.xml')
assert read('src/main/java/demo/App.java') == """package demo;

public class App {

    public static void main(String[] args) {
        int x = 1;

        System.out.println(x);
    }
}
"""
assert read('src/test/java/demo/AppTest.java') == """package demo;

class AppTest {

    void run() {
        App.main(new String[0]);
    }
}
"""
assert read('target/generated-sources/demo/demo/Generated.java') == """package demo;
public class Generated{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
assert read('target/Stray.java') == """package demo;
public class Stray{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
