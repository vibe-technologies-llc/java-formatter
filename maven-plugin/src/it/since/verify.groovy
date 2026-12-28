def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains('Reformatted: src/main/java/demo/Other.java')
assert !log.contains('App.java')
assert read('src/main/java/demo/Other.java') == """package demo;

public class Other {

    public static void main(String[] args) {
        int x = 1;

        System.out.println(x);
    }
}
"""
assert read('src/main/java/demo/App.java') == """package demo;
public class App{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
