using System;
using System.Drawing;
using System.Windows.Forms;

class Lab : Form {
    int count;
    Lab() {
        Text="Branch Lab";
        AutoScaleMode=AutoScaleMode.None;
        ClientSize=new Size(430,485);
        MinimumSize=new Size(446,524);
        Font=new Font("Segoe UI",11);
        BackColor=Color.FromArgb(241,244,240);
        ForeColor=Color.FromArgb(21,55,43);
        var title=new Label {Text="Accessibility test window",AutoSize=true,Left=20,Top=15,Font=new Font("Segoe UI",16,FontStyle.Bold)};
        var prompt=new Label{Text="Note",Left=22,Top=61};
        var note=new TextBox{Name="NoteField",AccessibleName="Note",Left=22,Top=87,Width=382};
        var check=new CheckBox{Text="Pin note",AccessibleName="Pin note",Top=131,Left=22,AutoSize=true};
        var increment=new Button{Text="Add one",AccessibleName="Add one",Left=22,Top=171,Width=120,Height=40};
        var output=new Label{Text="Count 0",Left=160,Top=180,AutoSize=true};
        increment.Click+=(s,e)=>output.Text="Count "+(++count);
        var label=new Label{Text="Protected test field (dummy data)",Left=22,Top=235,AutoSize=true};
        var secret=new TextBox{UseSystemPasswordChar=true,AccessibleName="HiddenTestName",Text="DummySecret42",Left=22,Top=265,Width=382};
        Controls.AddRange(new Control[]{title,prompt,note,check,increment,output,label,secret});
        var pad=new Panel{Left=22,Top=313,Width=382,Height=92,BackColor=Color.FromArgb(198,233,205),AccessibleName="Mouse pad"};
        var report=new Label{Left=22,Top=417,AutoSize=true,Text="Test mouse actions on the green pad"};
        bool dragging=false;
        pad.MouseDown+=(s,e)=>{dragging=false;pad.Focus();};
        pad.MouseMove+=(s,e)=>{if(e.Button==MouseButtons.Left)dragging=true;};
        pad.MouseUp+=(s,e)=>{report.Text=dragging?"Dragged":e.Button==MouseButtons.Right?"Right click": "Click";};
        int last=0;
        pad.MouseDoubleClick+=(s,e)=>{last=Environment.TickCount;};
        pad.MouseUp+=(s,e)=>{if(last!=0 && Environment.TickCount-last<350)report.Text="Double click";};
        pad.MouseEnter+=(s,e)=>{if(ActiveForm==this)note.Focus();};
        note.MouseWheel+=(s,e)=>report.Text="Scrolled";
        pad.MouseWheel+=(s,e)=>report.Text="Scrolled";
        Controls.AddRange(new Control[]{pad,report});
    }
    [STAThread] static void Main(){
        Application.EnableVisualStyles();
        Application.Run(new Lab());
    }
}
