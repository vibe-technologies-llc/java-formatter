def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains('Skipping java-formatter: java-formatter.formatBeforeCompile is false')
assert log.contains('Would reformat: src/main/java/demo/App.java')
assert read('src/main/java/demo/App.java') == """package demo;
public class App{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
