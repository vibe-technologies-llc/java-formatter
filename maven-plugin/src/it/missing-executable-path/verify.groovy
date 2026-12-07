def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains("java-formatter was not found as 'missing/java-formatter'. Looked in:")
assert log.contains(new File(basedir, 'missing/java-formatter').path)
assert read('src/main/java/demo/App.java') == """package demo;
public class App{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
